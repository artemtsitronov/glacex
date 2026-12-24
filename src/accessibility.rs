use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use accesskit::{
    ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId, Toggled,
    TreeId, TreeInfo, TreeUpdate,
};
use accesskit_winit::Adapter;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use crate::geometry::Rect;
use crate::id::Id;
use crate::widget::{AccessibilityContext, PaintContext, Widget};

const WINDOW_NODE: NodeId = NodeId(0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Role {
    #[default]
    Container,
    Label,
    Button,
    CheckBox,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Description {
    role: Role,
    label: Option<String>,
    checked: Option<bool>,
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

#[derive(Default)]
pub(crate) struct NodeList {
    nodes: Vec<WidgetNode>,
    known: HashSet<Id>,
    roots: Vec<Id>,
    parent: Option<usize>,
}

impl NodeList {
    fn open(&mut self, node: WidgetNode) -> Option<usize> {
        let outer = self.parent;
        if self.known.insert(node.id) {
            match outer {
                Some(parent) => self.nodes[parent].children.push(node.id),
                None => self.roots.push(node.id),
            }
            self.parent = Some(self.nodes.len());
            self.nodes.push(node);
        }
        outer
    }
}

impl PaintContext<'_> {
    pub(crate) fn open_node(&mut self, widget: &dyn Widget, bounds: Rect) -> Option<usize> {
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
        self.accessibility.as_mut()?.open(node)
    }

    pub(crate) fn close_node(&mut self, parent: Option<usize>) {
        if let Some(list) = &mut self.accessibility {
            list.parent = parent;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Action {
    Focus(Id),
    Click(Id),
}

#[derive(Default)]
pub(crate) struct Accessibility {
    active: bool,
    had_actions: bool,
    actions: Vec<Action>,
    list: NodeList,
    focused: Option<Id>,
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
        let accepts = self
            .list
            .nodes
            .iter()
            .any(|node| node.id == id && node.focusable);
        if !accepts {
            return;
        }
        match request.action {
            accesskit::Action::Focus => self.actions.push(Action::Focus(id)),
            accesskit::Action::Click => self.actions.push(Action::Click(id)),
            _ => {}
        }
    }

    pub(crate) fn tree(&self, title: &str, scale_factor: f64) -> TreeUpdate {
        let mut window = Node::new(accesskit::Role::Window);
        window.set_label(title);
        window.set_children(node_ids(&self.list.roots));
        let mut nodes = vec![(WINDOW_NODE, window)];
        nodes.extend(
            self.list
                .nodes
                .iter()
                .map(|node| (node_id(node.id), platform_node(node, scale_factor))),
        );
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

fn platform_node(widget: &WidgetNode, scale_factor: f64) -> Node {
    let role = match widget.description.role {
        Role::Container => accesskit::Role::GenericContainer,
        Role::Label => accesskit::Role::Label,
        Role::Button => accesskit::Role::Button,
        Role::CheckBox => accesskit::Role::CheckBox,
    };
    let mut node = Node::new(role);
    if let Some(label) = &widget.description.label {
        node.set_value(label.as_str());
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
    if widget.focusable {
        node.add_action(accesskit::Action::Focus);
        node.add_action(accesskit::Action::Click);
    }
    node.set_children(node_ids(&widget.children));
    node
}

#[derive(Default)]
struct Shared {
    active: AtomicBool,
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

    pub(crate) fn end_frame(&mut self, accessibility: &Accessibility, window: &Window) {
        if accessibility.active {
            self.adapter
                .update_if_active(|| accessibility.tree(&window.title(), window.scale_factor()));
        }
    }
}
