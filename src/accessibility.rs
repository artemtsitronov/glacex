mod text_runs;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use accesskit::{
    ActionData, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId,
    ScrollUnit, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_winit::Adapter;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use crate::geometry::{Point, Rect};
use crate::id::Id;
use crate::input::{Movement, TextRequest};
use crate::widget::{AccessibilityContext, Axis, PaintContext, Widget};

pub(crate) use text_runs::{SpokenText, TextRuns};

const WINDOW_NODE: NodeId = NodeId(0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Role {
    #[default]
    Container,
    Label,
    Button,
    CheckBox,
    ScrollView,
    TextInput,
    PasswordInput,
    MultilineTextInput,
}

impl Role {
    fn is_text_field(self) -> bool {
        matches!(
            self,
            Role::TextInput | Role::PasswordInput | Role::MultilineTextInput
        )
    }
}

pub(crate) struct TextFieldDescription<'a> {
    pub(crate) role: Role,
    pub(crate) name: Option<&'a str>,
    pub(crate) placeholder: &'a str,
    pub(crate) value: Option<String>,
    pub(crate) is_empty: bool,
    pub(crate) read_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ScrollPosition {
    scroller: Id,
    offset: Point,
    max_offset: Point,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Description {
    role: Role,
    label: Option<String>,
    name: Option<String>,
    placeholder: Option<String>,
    read_only: bool,
    checked: Option<bool>,
    scroll: Option<ScrollPosition>,
}

impl AccessibilityContext<'_> {
    pub(crate) fn set_role(&mut self, role: Role) {
        self.description.role = role;
    }

    pub(crate) fn set_label(&mut self, label: &str) {
        self.description.role = Role::Label;
        self.description.label = Some(label.to_owned());
    }

    pub(crate) fn set_checked(&mut self, checked: bool) {
        self.description.checked = Some(checked);
    }

    pub(crate) fn set_scroll(&mut self, offset: Point, max_offset: Point) {
        self.description.role = Role::ScrollView;
        self.description.scroll = Some(ScrollPosition {
            scroller: self.id,
            offset,
            max_offset,
        });
    }

    pub(crate) fn set_text_field(&mut self, field: TextFieldDescription<'_>) {
        let description = &mut self.description;
        let placeholder = (!field.placeholder.is_empty()).then_some(field.placeholder);
        description.role = field.role;
        description.name = field.name.map(str::to_owned);
        description.placeholder = placeholder
            .filter(|_| field.is_empty && field.name != placeholder)
            .map(str::to_owned);
        description.label = field.value;
        description.read_only = field.read_only;
    }

    pub(crate) fn state<S: 'static>(&mut self) -> Option<&mut S> {
        self.store.get::<S>(self.id)
    }
}

#[derive(Clone, Debug)]
struct WidgetNode {
    id: Id,
    bounds: Rect,
    description: Description,
    disabled: bool,
    focusable: bool,
    children: Vec<Id>,
}

#[derive(Clone, Copy, Default)]
pub(crate) enum Parent {
    #[default]
    Window,
    Node(usize),
    TextField(usize),
}

#[derive(Default)]
pub(crate) struct NodeList {
    nodes: Vec<WidgetNode>,
    known: HashSet<Id>,
    roots: Vec<Id>,
    parent: Parent,
    texts: HashMap<Id, SpokenText>,
}

impl NodeList {
    pub(crate) fn add_text(&mut self, field: Id, text: SpokenText) {
        self.texts.insert(field, text);
    }

    fn open(&mut self, node: WidgetNode) -> Parent {
        let outer = self.parent;
        if let Parent::TextField(field) = outer {
            let scroll = &mut self.nodes[field].description.scroll;
            *scroll = scroll.or(node.description.scroll);
            return outer;
        }
        if self.known.insert(node.id) {
            match outer {
                Parent::Node(parent) => self.nodes[parent].children.push(node.id),
                _ => self.roots.push(node.id),
            }
            self.parent = if node.description.role.is_text_field() {
                Parent::TextField(self.nodes.len())
            } else {
                Parent::Node(self.nodes.len())
            };
            self.nodes.push(node);
        }
        outer
    }
}

impl PaintContext<'_> {
    pub(crate) fn open_node(&mut self, widget: &dyn Widget, bounds: Rect) -> Option<Parent> {
        self.accessibility.as_ref()?;
        let id = self.widget_id();
        let mut context = AccessibilityContext {
            store: self.store_mut(),
            id,
            description: Description::default(),
        };
        widget.accessibility(&mut context);
        let node = WidgetNode {
            id,
            bounds,
            description: context.description,
            disabled: self.is_disabled(),
            focusable: widget.is_focusable() && !self.is_disabled(),
            children: Vec::new(),
        };
        Some(self.accessibility.as_mut()?.open(node))
    }

    pub(crate) fn node_parent(&self) -> Option<Parent> {
        self.accessibility.as_ref().map(|list| list.parent)
    }

    pub(crate) fn close_node(&mut self, parent: Option<Parent>) {
        if let (Some(list), Some(parent)) = (&mut self.accessibility, parent) {
            list.parent = parent;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    Text(Id, TextRequest),
    Focus(Id),
    Click(Id),
    ScrollIntoView(Id),
    Scroll(Id, Axis, Movement),
}

#[derive(Default)]
pub(crate) struct Accessibility {
    active: bool,
    had_actions: bool,
    actions: Vec<Action>,
    list: NodeList,
    focused: Option<Id>,
    sent: HashMap<Id, Rc<TextRuns>>,
}

impl Accessibility {
    pub(crate) fn start_nodes(&self) -> Option<NodeList> {
        self.active.then(NodeList::default)
    }

    pub(crate) fn finish(&mut self, list: Option<NodeList>, focused: Option<Id>) {
        self.list = list.unwrap_or_default();
        self.focused = focused;
    }

    pub(crate) fn take_actions(&mut self) -> Vec<Action> {
        let actions = std::mem::take(&mut self.actions);
        self.had_actions = !actions.is_empty();
        actions
    }

    pub(crate) fn take_had_actions(&mut self) -> bool {
        std::mem::take(&mut self.had_actions)
    }

    pub(crate) fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub(crate) fn receive(&mut self, request: &ActionRequest) {
        let id = Id::from_hash(request.target_node.0);
        let Some(node) = self.list.nodes.iter().find(|node| node.id == id) else {
            self.actions.extend(self.show_run(request));
            return;
        };
        if let Some(request) = self.text_request(node, request) {
            self.actions.push(Action::Text(id, request));
            return;
        }
        let scroller = node.description.scroll.map(|scroll| scroll.scroller);
        let scrolls = scroller.is_some();
        let clickable = node.focusable && !node.description.role.is_text_field();
        let scroll = |axis: Axis, direction: f32| {
            let movement = match request.data {
                Some(ActionData::ScrollUnit(ScrollUnit::Item)) => Movement::Lines(direction),
                _ => Movement::Pages(direction),
            };
            Action::Scroll(scroller.unwrap_or(id), axis, movement)
        };
        let action = match request.action {
            accesskit::Action::Focus if node.focusable => Action::Focus(id),
            accesskit::Action::Click if clickable => Action::Click(id),
            accesskit::Action::ScrollIntoView => Action::ScrollIntoView(id),
            accesskit::Action::ScrollUp if scrolls => scroll(Axis::Vertical, -1.0),
            accesskit::Action::ScrollDown if scrolls => scroll(Axis::Vertical, 1.0),
            accesskit::Action::ScrollLeft if scrolls => scroll(Axis::Horizontal, -1.0),
            accesskit::Action::ScrollRight if scrolls => scroll(Axis::Horizontal, 1.0),
            _ => return,
        };
        self.actions.push(action);
    }

    fn show_run(&self, request: &ActionRequest) -> Option<Action> {
        if request.action != accesskit::Action::ScrollIntoView {
            return None;
        }
        self.shown_texts().find_map(|(id, text)| {
            let start = text.runs.run_start(id, request.target_node)?;
            let node = self.list.nodes.iter().find(|node| node.id == id)?;
            Some(match node.description.role {
                Role::MultilineTextInput => Action::Text(id, TextRequest::Show(start)),
                _ => Action::ScrollIntoView(id),
            })
        })
    }

    fn text_request(&self, node: &WidgetNode, request: &ActionRequest) -> Option<TextRequest> {
        if node.disabled || !node.description.role.is_text_field() {
            return None;
        }
        let is_editable = !node.description.read_only;
        match (request.action, request.data.as_ref()?) {
            (accesskit::Action::SetValue, ActionData::Value(text)) if is_editable => {
                Some(TextRequest::SetText(text.to_string()))
            }
            (accesskit::Action::ReplaceSelectedText, ActionData::Value(text)) if is_editable => {
                Some(TextRequest::ReplaceSelection(text.to_string()))
            }
            (accesskit::Action::SetTextSelection, ActionData::SetTextSelection(selection)) => {
                let runs = &self.list.texts.get(&node.id)?.runs;
                let (anchor, _) = runs.place(node.id, selection.anchor)?;
                let caret = runs.place(node.id, selection.focus)?;
                Some(TextRequest::Select { anchor, caret })
            }
            _ => None,
        }
    }

    pub(crate) fn forget_sent(&mut self) {
        self.sent.clear();
    }

    pub(crate) fn changes(&mut self, title: &str, scale_factor: f64) -> TreeUpdate {
        let update = self.tree_without(&self.sent, title, scale_factor);
        let texts = self.shown_texts();
        self.sent = texts.map(|(id, text)| (id, text.runs.clone())).collect();
        update
    }

    #[cfg(test)]
    pub(crate) fn tree(&self, title: &str, scale_factor: f64) -> TreeUpdate {
        self.tree_without(&HashMap::new(), title, scale_factor)
    }

    fn shown_texts(&self) -> impl Iterator<Item = (Id, &SpokenText)> {
        let nodes = self.list.nodes.iter();
        nodes.filter_map(|node| Some((node.id, self.list.texts.get(&node.id)?)))
    }

    fn tree_without(
        &self,
        known: &HashMap<Id, Rc<TextRuns>>,
        title: &str,
        scale_factor: f64,
    ) -> TreeUpdate {
        let mut window = Node::new(accesskit::Role::Window);
        window.set_label(title);
        window.set_children(node_ids(&self.list.roots));
        let mut nodes = vec![(WINDOW_NODE, window)];
        nodes.extend(self.list.nodes.iter().map(|node| {
            (
                node_id(node.id),
                platform_node(node, self.list.texts.get(&node.id), scale_factor),
            )
        }));
        for (field, text) in self.shown_texts() {
            let runs = known.get(&field);
            if !runs.is_some_and(|runs| Rc::ptr_eq(runs, &text.runs)) {
                nodes.extend(text.runs.nodes(field));
            }
        }
        TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(WINDOW_NODE)),
            tree_id: TreeId::ROOT,
            focus: self
                .focused
                .filter(|id| self.list.known.contains(id))
                .map_or(WINDOW_NODE, node_id),
        }
    }
}

fn node_id(id: Id) -> NodeId {
    NodeId(id.to_hash())
}

fn node_ids(ids: &[Id]) -> Vec<NodeId> {
    ids.iter().copied().map(node_id).collect()
}

fn platform_node(widget: &WidgetNode, text: Option<&SpokenText>, scale_factor: f64) -> Node {
    let role = match widget.description.role {
        Role::Container => accesskit::Role::GenericContainer,
        Role::Label => accesskit::Role::Label,
        Role::Button => accesskit::Role::Button,
        Role::CheckBox => accesskit::Role::CheckBox,
        Role::ScrollView => accesskit::Role::ScrollView,
        Role::TextInput => accesskit::Role::TextInput,
        Role::PasswordInput => accesskit::Role::PasswordInput,
        Role::MultilineTextInput => accesskit::Role::MultilineTextInput,
    };
    let mut node = Node::new(role);
    if let Some(label) = &widget.description.label {
        node.set_value(label.as_str());
    }
    if let Some(name) = &widget.description.name {
        node.set_label(name.as_str());
    }
    if let Some(placeholder) = &widget.description.placeholder {
        node.set_placeholder(placeholder.as_str());
    }
    if widget.description.read_only {
        node.set_read_only();
    }
    if let Some(checked) = widget.description.checked {
        node.set_toggled(Toggled::from(checked));
    }
    let bounds = widget.bounds;
    node.set_bounds(accesskit::Rect {
        x0: f64::from(bounds.x()) * scale_factor,
        y0: f64::from(bounds.y()) * scale_factor,
        x1: f64::from(bounds.right()) * scale_factor,
        y1: f64::from(bounds.bottom()) * scale_factor,
    });
    if widget.disabled {
        node.set_disabled();
    }
    if widget.description.role.is_text_field() && !widget.disabled {
        node.add_action(accesskit::Action::SetTextSelection);
        if !widget.description.read_only {
            node.add_action(accesskit::Action::SetValue);
            node.add_action(accesskit::Action::ReplaceSelectedText);
        }
    }
    if widget.focusable {
        node.add_action(accesskit::Action::Focus);
        let is_text_field = widget.description.role.is_text_field();
        if widget.description.scroll.is_none() && !is_text_field {
            node.add_action(accesskit::Action::Click);
        }
    }
    if let Some(ScrollPosition {
        offset, max_offset, ..
    }) = widget.description.scroll
    {
        node.set_clips_children();
        node.add_child_action(accesskit::Action::ScrollIntoView);
        node.set_scroll_x_min(0.0);
        node.set_scroll_x(f64::from(offset.x) * scale_factor);
        node.set_scroll_x_max(f64::from(max_offset.x) * scale_factor);
        node.set_scroll_y_min(0.0);
        node.set_scroll_y(f64::from(offset.y) * scale_factor);
        node.set_scroll_y_max(f64::from(max_offset.y) * scale_factor);
        for (has_room, action) in [
            (offset.x > 0.0, accesskit::Action::ScrollLeft),
            (offset.x < max_offset.x, accesskit::Action::ScrollRight),
            (offset.y > 0.0, accesskit::Action::ScrollUp),
            (offset.y < max_offset.y, accesskit::Action::ScrollDown),
        ] {
            if has_room {
                node.add_action(action);
            }
        }
    }
    node.set_children(node_ids(&widget.children));
    if let Some(text) = text {
        text.describe(&mut node, widget.id, bounds, scale_factor);
    }
    node
}

#[derive(Default)]
struct Shared {
    active: AtomicBool,
    has_new_reader: AtomicBool,
    requests: Mutex<Vec<ActionRequest>>,
}

struct Handler {
    shared: Arc<Shared>,
    window: Weak<Window>,
}

impl Handler {
    fn wake(&self) {
        if let Some(window) = self.window.upgrade() {
            window.request_redraw();
        }
    }
}

impl ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.shared.has_new_reader.store(true, Ordering::Release);
        self.shared.active.store(true, Ordering::Release);
        self.wake();
        None
    }
}

impl ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        self.shared
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        self.wake();
    }
}

impl DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {
        self.shared.active.store(false, Ordering::Release);
    }
}

pub(crate) struct ScreenReader {
    adapter: Adapter,
    shared: Arc<Shared>,
}

impl ScreenReader {
    pub(crate) fn new(event_loop: &ActiveEventLoop, window: &Arc<Window>) -> ScreenReader {
        let shared = Arc::new(Shared::default());
        let handler = || Handler {
            shared: shared.clone(),
            window: Arc::downgrade(window),
        };
        let adapter = Adapter::with_direct_handlers(
            event_loop,
            window.as_ref(),
            handler(),
            handler(),
            handler(),
        );
        ScreenReader { adapter, shared }
    }

    pub(crate) fn process_event(&mut self, window: &Window, event: &WindowEvent) {
        self.adapter.process_event(window, event);
    }

    pub(crate) fn begin_frame(&mut self, accessibility: &mut Accessibility) {
        accessibility.set_active(self.shared.active.load(Ordering::Acquire));
        let requests = std::mem::take(
            &mut *self
                .shared
                .requests
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        for request in &requests {
            accessibility.receive(request);
        }
    }

    pub(crate) fn end_frame(&mut self, accessibility: &mut Accessibility, window: &Window) {
        if accessibility.active {
            let shared = &self.shared;
            self.adapter.update_if_active(|| {
                if shared.has_new_reader.swap(false, Ordering::AcqRel) {
                    accessibility.forget_sent();
                }
                accessibility.changes(&window.title(), window.scale_factor())
            });
        }
    }
}
