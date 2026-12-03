use std::sync::Arc;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use super::engine::Engine;
use crate::geometry::{Point, Size};
use crate::render::Painter;
use crate::style::Color;
use crate::widget::Widget;

type View = Box<dyn FnMut() -> Box<dyn Widget>>;

struct Runner {
    window: Option<Arc<Window>>,
    engine: Engine,
    view: View,
    last_frame: Instant,
    continuing: bool,
    painter: Option<Painter>,
}

/// Temporary (app struct will replace this)
#[doc(hidden)]
pub fn run_view(view: impl FnMut() -> Box<dyn Widget> + 'static) {
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!("OH NO! failed to crate event loop: {error}");
            return;
        }
    };
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut runner = Runner {
        window: None,
        engine: Engine::default(),
        view: Box::new(view),
        last_frame: Instant::now(),
        continuing: false,
        painter: None,
    };
    if let Err(error) = event_loop.run_app(&mut runner) {
        eprintln!("OOPS. event loop exited with an error: {error}")
    }
}

fn logical_size(window: &Window) -> Size {
    let size = window.inner_size().to_logical::<f32>(window.scale_factor());
    Size {
        width: size.width,
        height: size.height,
    }
}

fn frame_time(window: &Window) -> f32 {
    window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .map(|mz| 1000.0 / mz as f32)
        .unwrap_or(1.0 / 60.0)
}

impl ApplicationHandler for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        match event_loop.create_window(Window::default_attributes()) {
            Ok(window) => {
                let window = Arc::new(window);
                let mut painter = pollster::block_on(Painter::new(window.clone()));
                painter.set_background(Color::linear_rgb(0.1, 0.1, 0.12));
                self.painter = Some(painter);

                window.request_redraw();
                self.window = Some(window);
            }
            Err(error) => {
                eprintln!("WHAT A SHAME! failed to create window: {error}");
            }
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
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

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::CursorMoved { position, .. } => {
                let logical = position.to_logical::<f32>(window.scale_factor());
                self.engine.mouse_mut().move_to(Point {
                    x: logical.x,
                    y: logical.y,
                });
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
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(painter) = &mut self.painter {
                    painter.set_scale_factor(scale_factor);
                }
                window.request_redraw();
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    if let Some(painter) = &mut self.painter {
                        painter.resize(size.width, size.height);
                    }
                }
                window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let Some(painter) = &mut self.painter else {
                    return;
                };

                let now = Instant::now();
                let elapsed = now.duration_since(self.last_frame).as_secs_f32();
                let dt = if self.continuing {
                    elapsed.min(0.1)
                } else {
                    frame_time(&window)
                };
                let scale_factor = window.scale_factor() as f32;
                self.last_frame = now;

                painter.begin_frame();
                self.engine.begin_frame();
                let root = (self.view)();
                let request = self.engine.paint_frame(
                    root.as_ref(),
                    logical_size(&window),
                    dt,
                    scale_factor,
                    painter,
                );
                self.continuing = request.wants_frame;
                painter.draw(self.engine.draw_queue());
                painter.present();

                if request.wants_frame {
                    window.request_redraw();
                }
                event_loop.set_control_flow(match request.wake_after {
                    Some(delay) => ControlFlow::WaitUntil(Instant::now() + delay),
                    None => ControlFlow::Wait,
                });
            }
            _ => {}
        }
    }
}
