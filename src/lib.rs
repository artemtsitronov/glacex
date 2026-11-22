//! gpu ui library built on wgpu, winit and taffy

// long story short:
pub mod accessibility;
pub mod accordion;
pub mod alignment;
pub mod animation;
pub mod badge;
pub mod border;
pub mod button;
pub mod card;
pub mod checkbox;
pub mod color;
pub mod container;
pub mod divider;
pub mod draw_queue;
pub mod edges;
pub mod expanded;
pub mod fill;
pub mod flex;
pub mod geometry;
pub mod highlight;
pub mod hit_map;
pub mod icons;
pub mod id;
pub mod interaction;
pub mod label;
pub mod layout;
pub mod length;
pub mod misc;
pub mod mouse;
pub mod painter;
pub mod path_sdf_atlas;
pub mod progress_bar;
pub mod radio_button;
pub mod scroll_view;
pub mod scrolling;
pub mod sdf;
pub mod select_box;
pub mod shadow;
pub mod shapes;
pub mod slider;
pub mod stateful;
pub mod store;
pub mod switch;
pub mod tabs;
pub mod tessellate;
pub mod text;
pub mod text_area;
pub mod text_edit;
pub mod text_input;
pub mod theme;
pub mod ui;
pub mod widget;

pub use accessibility::*;
pub use accordion::*;
pub use alignment::*;
pub use animation::*;
pub use badge::*;
pub use border::*;
pub use button::*;
pub use card::*;
pub use checkbox::*;
pub use color::*;
pub use container::*;
pub use divider::*;
pub use draw_queue::*;
pub use expanded::*;
pub use fill::*;
pub use geometry::*;
pub use highlight::*;
pub use hit_map::*;
pub use icons::*;
pub use id::*;
pub use interaction::*;
pub use label::*;
pub use layout::*;
pub use misc::*;
pub use mouse::*;
pub use painter::*;
pub use path_sdf_atlas::*;
pub use progress_bar::*;
pub use radio_button::*;
pub use scroll_view::*;
pub use scrolling::*;
pub use sdf::*;
pub use select_box::*;
pub use shadow::*;
pub use shapes::*;
pub use slider::*;
pub use stateful::*;
pub use store::*;
pub use switch::*;
pub use tabs::*;
pub use tessellate::*;
pub use text::*;
pub use text_area::*;
pub use text_edit::*;
pub use text_input::*;
pub use theme::*;
pub use ui::*;
pub use widget::*;
use winit::dpi::LogicalPosition;
pub use winit::window::CursorIcon;
// ...and that's the Harry Potter plot

use accesskit_winit::Adapter;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

type UpdateFn<W> = Box<dyn FnMut(&mut W)>;

// entry point, root is built once and redrawn every frame, update runs before drawing
pub struct App<W: Widget> {
    window: Option<Arc<Window>>,
    ui: Option<Ui>,
    root: W,
    update_fn: Option<UpdateFn<W>>,
    window_attributes: Option<winit::window::WindowAttributes>,
    accessibility_enabled: bool,
    accesskit_adapter: Option<Adapter>,
    accessibility_tree: SharedTree,
}

impl<W: Widget> App<W> {
    pub fn new(root: W) -> Self {
        App {
            window: None,
            ui: None,
            root,
            update_fn: None,
            window_attributes: None,
            accessibility_enabled: false,
            accesskit_adapter: None,
            accessibility_tree: SharedTree::default(),
        }
    }

    pub fn window_attributes(mut self, attributes: winit::window::WindowAttributes) -> Self {
        self.window_attributes = Some(attributes);
        self
    }

    // accesskit backs this with at spi on linux uia on windows nsaccessibility on macos
    pub fn accessibility_enabled(mut self, enabled: bool) -> Self {
        self.accessibility_enabled = enabled;
        self
    }

    pub fn window_size(mut self, width: u32, height: u32) -> Self {
        let size = winit::dpi::LogicalSize::new(width, height);
        let attrs = self
            .window_attributes
            .unwrap_or_default()
            .with_inner_size(size);
        self.window_attributes = Some(attrs);
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        let attrs = self
            .window_attributes
            .unwrap_or_default()
            .with_title(title.into());
        self.window_attributes = Some(attrs);
        self
    }

    // runs before drawing, use Column::get_mut/Row::get_mut to pull widgets back out
    pub fn update(mut self, f: impl FnMut(&mut W) + 'static) -> Self {
        self.update_fn = Some(Box::new(f));
        self
    }

    pub fn run(self) {
        let _ = env_logger::try_init();

        let event_loop = match EventLoop::new() {
            Ok(event_loop) => event_loop,
            Err(error) => {
                eprintln!("failed to create event loop: {error}");
                return;
            }
        };
        event_loop.set_control_flow(ControlFlow::Wait);

        let mut app = self;
        if let Err(error) = event_loop.run_app(&mut app) {
            eprintln!("application event loop exited with an error: {error}");
        }
    }
}

impl<W: Widget> ApplicationHandler for App<W> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = self
            .window_attributes
            .take()
            .unwrap_or_else(Window::default_attributes);
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                eprintln!("failed to create window: {error}");
                event_loop.exit();
                return;
            }
        };

        if self.accessibility_enabled {
            let adapter = Adapter::with_direct_handlers(
                event_loop,
                &window,
                AccessibilityActivationHandler {
                    tree: SharedTree(self.accessibility_tree.0.clone()),
                },
                AccessibilityActionHandler,
                AccessibilityDeactivationHandler,
            );
            self.accesskit_adapter = Some(adapter);
        }

        window.set_visible(true);

        let mut ui = pollster::block_on(Ui::new(window.clone()));
        ui.set_theme(Theme::default());
        self.root.on_start(&mut ui);
        self.window = Some(window);
        self.ui = Some(ui);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let Some(adapter) = &mut self.accesskit_adapter
            && let Some(window) = &self.window
        {
            adapter.process_event(window, &event);
        }

        let ui = match self.ui.as_mut() {
            Some(ui) => ui,
            None => return,
        };

        match event {
            WindowEvent::CloseRequested => event_loop.exit(), // imagine you not being able to exit, because I forgot to implement this

            WindowEvent::RedrawRequested => {
                ui.begin_frame();
                if let Some(update_fn) = self.update_fn.as_mut() {
                    update_fn(&mut self.root);
                }
                let _ = self.root.ui(ui);

                if self.accessibility_enabled {
                    *self.accessibility_tree.0.lock().unwrap() = ui.accessibility_nodes();

                    if let Some(adapter) = &mut self.accesskit_adapter {
                        adapter.update_if_active(|| {
                            self.accessibility_tree
                                .build_update(ui.accessibility_focus())
                        });
                    }
                }

                if ui.key_pressed(Key::Named(NamedKey::Tab)) {
                    ui.advance_focus(ui.shift_held());
                } else if ui.mouse_pressed_this_frame() && !ui.focus_requested_this_frame() {
                    ui.clear_focus();
                }

                ui.render();
                ui.end_frame();
                self.window.as_ref().unwrap().request_redraw();
            }

            WindowEvent::Resized(size) => {
                ui.resize(size.width, size.height);
            }

            WindowEvent::CursorMoved { position, .. } => {
                let logical: LogicalPosition<f64> =
                    position.to_logical(self.window.as_ref().unwrap().scale_factor());
                ui.update_mouse_position(logical.x, logical.y);
            }

            WindowEvent::MouseInput { state, button, .. } => match button {
                MouseButton::Left => {
                    ui.set_mouse_pressed(state == ElementState::Pressed);
                    ui.set_mouse_released(state == ElementState::Released);
                }
                MouseButton::Right => {
                    ui.set_mouse_right_pressed(state == ElementState::Pressed);
                    ui.set_mouse_right_released(state == ElementState::Released);
                }
                MouseButton::Middle => {
                    ui.set_mouse_middle_pressed(state == ElementState::Pressed);
                    ui.set_mouse_middle_released(state == ElementState::Released);
                }
                _ => {}
            },

            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    winit::event::MouseScrollDelta::LineDelta(x, y) => (x * 20.0, y * 20.0),
                    winit::event::MouseScrollDelta::PixelDelta(pos) => {
                        let logical: LogicalPosition<f32> =
                            pos.to_logical(self.window.as_ref().unwrap().scale_factor());
                        (logical.x, logical.y)
                    }
                };
                ui.set_scroll_delta_x(dx);
                ui.set_scroll_delta_y(dy);
            }

            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let Some(text) = &event.text {
                        ui.push_typed_text(text);
                    }
                    ui.mark_key_pressed(event.logical_key.clone());
                    if let PhysicalKey::Code(_) = event.physical_key {
                        ui.mark_physical_key_pressed(event.physical_key);
                    }
                }
            }

            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                ui.set_shift_held(state.shift_key());
                ui.set_ctrl_held(modifiers.state().control_key());
            }

            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                ui.set_scale_factor(scale_factor);
            }

            _ => {}
        }
    }
}
