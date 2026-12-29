use std::sync::Arc;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::MouseScrollDelta::{LineDelta, PixelDelta};
use winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

use super::engine::Engine;
use super::input_method::{InputMethod, InputMethodStep};
use crate::advanced::take_pending_change;
use crate::clipboard::system_clipboard;
use crate::error::Error;
use crate::geometry::{Point, Size};
use crate::input::{InputMethodEvent, Modifiers};
use crate::render::Painter;
use crate::style::CursorIcon;
use crate::widget::FrameInfo;
use crate::{App, Ui};

const WHEEL_LINE_PIXELS: f32 = 40.0;

struct Runner<A: App> {
    app: A,
    ui: Ui,
    window: Option<Arc<Window>>,
    engine: Engine,
    last_frame: Instant,
    continuing: bool,
    painter: Option<Painter>,
    cursor_icon: CursorIcon,
    input_method: InputMethod,
    #[cfg(feature = "accessibility")]
    screen_reader: Option<crate::accessibility::ScreenReader>,
    error: Option<Error>,
}

impl<A: App> Runner<A> {
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: Error) {
        self.error = Some(error);
        event_loop.exit();
    }
}

pub(crate) fn run_app<A: App>(app: A) -> Result<(), Error> {
    let event_loop = EventLoop::new().map_err(|err| Error::EventLoop(Box::from(err)))?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut ui = Ui::default();
    ui.clipboard = system_clipboard();
    let mut runner = Runner {
        app,
        ui,
        window: None,
        engine: Engine::default(),
        last_frame: Instant::now(),
        continuing: false,
        painter: None,
        cursor_icon: CursorIcon::default(),
        input_method: InputMethod::default(),
        #[cfg(feature = "accessibility")]
        screen_reader: None,
        error: None,
    };
    let result = event_loop.run_app(&mut runner);
    if let Some(error) = runner.error.take() {
        return Err(error);
    }
    result.map_err(|err| Error::EventLoop(Box::from(err)))
}

fn logical_size(window: &Window) -> Size {
    let size = window.inner_size().to_logical::<f32>(window.scale_factor());
    Size {
        width: size.width,
        height: size.height,
    }
}

fn apply_to_input_method(window: &Window, step: InputMethodStep) {
    match step {
        InputMethodStep::TurnOff => window.set_ime_allowed(false),
        InputMethodStep::TurnOn => window.set_ime_allowed(true),
        InputMethodStep::Place(area) => {
            let handle = window.window_handle().map(|handle| handle.as_raw());
            let takes_only_a_point = matches!(
                handle,
                Ok(RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_))
            );
            let top = if takes_only_a_point {
                area.bottom()
            } else {
                area.y()
            };
            window.set_ime_cursor_area(
                LogicalPosition::new(area.x(), top),
                LogicalSize::new(area.size.width, area.size.height),
            );
        }
    }
}

fn frame_time(window: &Window) -> f32 {
    window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .map(|millihertz| 1000.0 / millihertz as f32)
        .unwrap_or(1.0 / 60.0)
}

impl<A: App> ApplicationHandler for Runner<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        self.app.on_start(&mut self.ui);
        self.ui.apply_clipboard();

        let requests = std::mem::take(&mut self.ui.output);
        let mut attributes = Window::default_attributes();
        if let Some(title) = requests.title {
            attributes = attributes.with_title(title);
        }
        if let Some([width, height]) = requests.size {
            attributes = attributes.with_inner_size(LogicalSize::new(width, height));
        }

        #[cfg(feature = "accessibility")]
        let attributes = attributes.with_visible(false);

        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.fail(event_loop, Error::Window(Box::from(error)));
                return;
            }
        };

        let waked = Arc::downgrade(&window);
        self.ui.clipboard.wake_with(Arc::new(move || {
            if let Some(window) = waked.upgrade() {
                window.request_redraw();
            }
        }));

        #[cfg(feature = "accessibility")]
        {
            self.screen_reader = Some(crate::accessibility::ScreenReader::new(event_loop, &window));
            window.set_visible(true);
        }

        let mut painter = match pollster::block_on(Painter::new(window.clone())) {
            Ok(painter) => painter,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        painter.set_background(self.ui.theme().bg_canvas);
        self.engine
            .request_focus(std::mem::take(&mut self.ui.focus_requests));
        {
            let root = self.app.view(&self.ui);
            let scale_factor = window.scale_factor() as f32;
            self.engine.paint_frame(
                &root,
                &self.ui.store,
                logical_size(&window),
                &mut painter,
                FrameInfo {
                    delta_time: 0.0,
                    scale_factor,
                    theme: self.ui.theme(),
                },
            );
        }
        let _ = take_pending_change();
        self.painter = Some(painter);

        window.request_redraw();
        self.window = Some(window);
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. })
            && let Some(window) = &self.window
        {
            window.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.clone() else {
            return;
        };

        #[cfg(feature = "accessibility")]
        if let Some(screen_reader) = &mut self.screen_reader {
            screen_reader.process_event(&window, &event);
        }

        match event {
            WindowEvent::CloseRequested => {
                let closes = self.app.on_close(&mut self.ui);
                self.ui.apply_clipboard();
                if closes {
                    event_loop.exit();
                } else {
                    window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let logical = position.to_logical::<f32>(window.scale_factor());
                self.engine.mouse_mut().move_to(Point {
                    x: logical.x,
                    y: logical.y,
                });
                window.request_redraw();
            }
            WindowEvent::CursorEntered { .. } => {
                self.engine.mouse_mut().enter();
                window.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                self.engine.mouse_mut().leave();
                window.request_redraw();
            }
            WindowEvent::Focused(active) => {
                self.engine.set_window_active(active);
                window.request_redraw();
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.engine
                    .keyboard_mut()
                    .set_modifiers(Modifiers::from_window(modifiers.state()));
                window.request_redraw();
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let keyboard = self.engine.keyboard_mut();
                match event.state {
                    ElementState::Pressed => keyboard.press(
                        event.physical_key,
                        &event.logical_key,
                        event.text.as_deref(),
                        event.repeat,
                    ),
                    ElementState::Released => keyboard.release(event.physical_key),
                }
                window.request_redraw();
            }
            WindowEvent::Ime(event) => {
                for event in InputMethodEvent::from_window(event) {
                    self.engine.keyboard_mut().push_input_method(event);
                }
                window.request_redraw();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let held = state == ElementState::Pressed;
                let mouse = self.engine.mouse_mut();
                match button {
                    MouseButton::Left => {
                        mouse.set_left(held, Instant::now());
                    }
                    MouseButton::Right => {
                        mouse.set_right(held);
                    }
                    MouseButton::Middle => {
                        mouse.set_middle(held);
                    }
                    _ => {}
                }
                window.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let mouse = self.engine.mouse_mut();
                match delta {
                    LineDelta(x, y) => mouse.add_wheel_notches(Point {
                        x: x * WHEEL_LINE_PIXELS,
                        y: y * WHEEL_LINE_PIXELS,
                    }),
                    PixelDelta(delta) => {
                        let logical = delta.to_logical::<f32>(window.scale_factor());
                        mouse.add_wheel(Point {
                            x: logical.x,
                            y: logical.y,
                        });
                    }
                }
                window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(painter) = &mut self.painter {
                    painter.set_scale_factor(scale_factor);
                }
                window.request_redraw();
            }
            WindowEvent::Resized(size) => {
                if size.width > 0
                    && size.height > 0
                    && let Some(painter) = &mut self.painter
                {
                    painter.resize(size.width, size.height);
                }
                window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let Some(painter) = &mut self.painter else {
                    return;
                };

                let now = Instant::now();
                let elapsed = now.duration_since(self.last_frame).as_secs_f32();
                let delta_time = if self.continuing {
                    elapsed.min(0.1)
                } else {
                    frame_time(&window)
                };
                let scale_factor = window.scale_factor() as f32;
                self.last_frame = now;

                painter.begin_frame();
                #[cfg(feature = "accessibility")]
                if let Some(screen_reader) = &mut self.screen_reader {
                    screen_reader.begin_frame(self.engine.accessibility_mut());
                }
                self.engine.begin_frame(self.ui.store.get_mut());
                self.engine.edit_text(
                    self.ui.store.get_mut(),
                    self.ui.clipboard.as_mut(),
                    painter,
                    now,
                );
                self.ui.input = self.engine.input_snapshot();
                self.ui.receive_clipboard(now);
                self.app.update(&mut self.ui);
                self.ui.apply_clipboard();
                let read_time_left = self.ui.start_clipboard_read(Instant::now());
                self.engine
                    .request_focus(std::mem::take(&mut self.ui.focus_requests));
                let widget_changed = take_pending_change();
                painter.set_background(self.ui.theme().bg_canvas);
                let request = {
                    let root = self.app.view(&self.ui);
                    self.engine.paint_frame(
                        &root,
                        &self.ui.store,
                        logical_size(&window),
                        painter,
                        FrameInfo {
                            delta_time,
                            scale_factor,
                            theme: self.ui.theme(),
                        },
                    )
                };
                #[cfg(feature = "accessibility")]
                if let Some(screen_reader) = &mut self.screen_reader {
                    screen_reader.end_frame(self.engine.accessibility_mut(), &window);
                }
                let wants_frame = request.wants_frame || widget_changed;
                self.continuing = wants_frame;
                painter.draw(self.engine.draw_queue());
                self.engine.clear_draw_queue();
                painter.present();
                let cursor_icon = self.engine.cursor_icon();
                if cursor_icon != self.cursor_icon {
                    self.cursor_icon = cursor_icon;
                    window.set_cursor(cursor_icon.to_window());
                }
                let target = self.engine.composition_target();
                for step in self.input_method.steps_to(target, scale_factor) {
                    apply_to_input_method(&window, step);
                }
                let requests = std::mem::take(&mut self.ui.output);
                if let Some(title) = requests.title
                    && window.title() != title
                {
                    window.set_title(&title);
                }
                if let Some([width, height]) = requests.size {
                    let _ = window.request_inner_size(LogicalSize::new(width, height));
                }

                if wants_frame {
                    window.request_redraw();
                }

                let wakes = [request.wake_after, requests.wake_after, read_time_left];
                let wake_after = wakes.into_iter().flatten().min();
                event_loop.set_control_flow(match wake_after {
                    Some(delay) => ControlFlow::WaitUntil(Instant::now() + delay),
                    None => ControlFlow::Wait,
                });
            }
            _ => {}
        }
    }
}
