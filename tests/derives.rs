//! Behaviour of the three derives. The compile errors are in `tests/compile.rs`.

use glacex::advanced::*;

// ---------- #[derive(Widget)] ----------

#[derive(Widget)]
#[widget(focusable)]
struct Probe {
    id: Option<Id>,
    disabled: bool,
    layout: LayoutProps,
    style: Option<u8>,
    tooltip: Option<String>,
}

impl Probe {
    fn new() -> Probe {
        Probe {
            id: None,
            disabled: false,
            layout: LayoutProps::default(),
            style: None,
            tooltip: None,
        }
    }
}

#[derive(Widget)]
struct Bare {}

#[derive(Widget)]
struct Container {
    layout: LayoutProps,
    children: Vec<u8>,
}

#[test]
fn a_widget_with_every_field_answers_for_every_capability() {
    let probe = Probe::new()
        .id("save")
        .disabled(true)
        .width(120)
        .height(Length::FILL)
        .margin(2)
        .visible(false)
        .flex(2.0)
        .style(7)
        .tooltip("hello");

    assert_eq!(probe.explicit_id(), Some(Id::new("save")));
    assert!(probe.is_disabled());
    assert!(probe.is_focusable());

    let layout = probe.layout_props();
    assert_eq!(layout.width, Length::Fixed(120.0));
    assert_eq!(layout.height, Length::Fill);
    assert_eq!(layout.margin.right, 2.0);
    assert!(!layout.visible);
    assert_eq!(layout.flex, 2.0);

    assert_eq!(probe.style, Some(7));
    assert_eq!(probe.tooltip.as_deref(), Some("hello"));
}

#[test]
fn a_widget_without_fields_keeps_the_default_answers() {
    let bare = Bare {};
    assert_eq!(bare.explicit_id(), None);
    assert!(!bare.is_disabled());
    assert!(!bare.is_focusable());
    assert_eq!(bare.layout_props(), LayoutProps::default());
}

#[test]
fn only_a_widget_with_children_gets_a_padding_builder() {
    let container = Container {
        layout: LayoutProps::default(),
        children: Vec::new(),
    }
    .padding([4, 8]);

    let padding = container.layout_props().padding.unwrap();
    assert_eq!(padding.top, 4.0);
    assert_eq!(padding.left, 8.0);
    assert!(container.children.is_empty());
}

#[test]
fn a_probe_without_the_marker_is_not_focusable() {
    #[derive(Widget)]
    struct Plain {
        disabled: bool,
    }
    assert!(!Plain { disabled: false }.is_focusable());
}

#[test]
fn a_plain_style_field_is_set_directly() {
    #[derive(Widget)]
    struct Styled {
        style: u8,
    }
    assert_eq!(Styled { style: 1 }.style(9).style, 9);
}

// ---------- #[derive(State)] ----------

#[derive(State, Default)]
struct BoxState {
    checked: bool,
    #[state(clamp(0.0, 1.0))]
    progress: f32,
    #[state(readonly)]
    weight: f32,
    label: String,
    changed: Changed,
}

#[test]
fn a_setter_marks_the_state_changed_only_when_the_value_changes() {
    let mut state = BoxState::default();
    assert!(!state.take_changed());

    state.set_checked(false); // already false
    assert!(!state.take_changed());

    state.set_checked(true);
    assert!(state.checked());
    assert!(state.take_changed());
    assert!(!state.take_changed(), "reported once");
}

#[test]
fn clamp_limits_the_value_and_a_clamped_repeat_is_not_a_change() {
    let mut state = BoxState::default();
    state.set_progress(5.0);
    assert_eq!(state.progress(), 1.0);
    assert!(state.take_changed());

    state.set_progress(9.0); // clamps to 1.0 again
    assert!(!state.take_changed());

    state.set_progress(-3.0);
    assert_eq!(state.progress(), 0.0);
}

#[test]
fn non_copy_fields_are_read_by_reference() {
    let mut state = BoxState::default();
    state.set_label("dark".to_string());
    assert_eq!(state.label(), "dark");
    assert_eq!(state.weight(), 0.0);
}

// ---------- #[derive(Style)] ----------

#[derive(Style, Clone, Debug)]
struct RowStyle {
    fill: Stateful<u8>,
    gap: Stateful<f32>,
    set: StyleMask,
}

impl RowStyle {
    fn from_theme(_theme: Theme) -> RowStyle {
        RowStyle {
            fill: Stateful::new(10),
            gap: Stateful::new(4.0),
            set: StyleMask::NONE,
        }
    }
}

fn the_themes_style() -> RowStyle {
    RowStyle::from_theme(Theme::default())
}

#[test]
fn only_the_fields_that_were_set_replace_the_themes() {
    let merged = RowStyle::new().gap(9.0).merge_onto(the_themes_style());
    assert_eq!(merged.gap, Stateful::new(9.0));
    assert_eq!(
        merged.fill,
        Stateful::new(10),
        "not set: comes from the theme"
    );
}

#[test]
fn nothing_set_means_the_themes_look() {
    let merged = RowStyle::new().merge_onto(the_themes_style());
    assert_eq!(merged.fill, Stateful::new(10));
    assert_eq!(merged.gap, Stateful::new(4.0));
}

#[test]
fn a_set_stateful_replaces_the_whole_field() {
    let hover = Stateful::new(1).hovered(2);
    let merged = RowStyle::new()
        .fill(hover.clone())
        .merge_onto(the_themes_style());
    assert_eq!(merged.fill, hover);
}

#[test]
fn default_is_new() {
    assert!(!RowStyle::default().set.contains(0));
}

#[derive(Style, Clone, Debug)]
struct ToggleStyle {
    fill: Stateful<u8>,
    set: StyleMask,
}

impl ToggleStyle {
    fn from_theme(_theme: Theme) -> ToggleStyle {
        ToggleStyle {
            fill: Stateful::new(10).hovered(11).disabled(99),
            set: StyleMask::NONE,
        }
    }
}

#[test]
fn a_set_field_without_a_disabled_value_keeps_the_themes_disabled_value() {
    let merged = ToggleStyle::new()
        .fill(Stateful::new(1).hovered(2))
        .merge_onto(ToggleStyle::from_theme(Theme::default()));
    assert_eq!(merged.fill, Stateful::new(1).hovered(2).disabled(99));
}

#[test]
fn a_set_disabled_value_replaces_the_themes() {
    let merged = ToggleStyle::new()
        .fill(Stateful::new(1).disabled(5))
        .merge_onto(ToggleStyle::from_theme(Theme::default()));
    assert_eq!(merged.fill, Stateful::new(1).disabled(5));
}
