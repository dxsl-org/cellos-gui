// SPDX-License-Identifier: MIT OR Apache-2.0
//! Presenting cost, CPU vs GPU: a window whose content below a still band
//! changes every frame (as a scroll: every row of it damaged), `--frames` frames
//! as fast as the presenter allows, then `--idle` seconds untouched, which
//! must present nothing. The GPU presenter waits for vertical sync, so its
//! fps stop at the display's refresh rate; the CPU one does not wait.
//!
//! `cargo run --release -p lipos-winit --features gpu --example bench_present
//! -- --size 3840x2160 [--frames 300] [--idle 5] [--backend cpu|gpu|both]`

use std::rc::Rc;
use std::time::{Duration, Instant};

use lipos::prelude::*;
use lipos::widgets::{Decoration, Space};
use lipos_winit::{Backend, Embedded};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

struct Options {
    size: (u32, u32),
    frames: u32,
    idle: Duration,
    backends: Vec<Backend>,
}

fn options() -> Options {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
    };
    let size = arg("--size")
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or((3840, 2160));
    let backends = match arg("--backend").map(String::as_str) {
        Some("cpu") => vec![Backend::Cpu],
        Some("gpu") => vec![Backend::Gpu],
        _ => vec![Backend::Cpu, Backend::Gpu],
    };
    Options {
        size,
        frames: arg("--frames").and_then(|s| s.parse().ok()).unwrap_or(300),
        idle: Duration::from_secs(arg("--idle").and_then(|s| s.parse().ok()).unwrap_or(5)),
        backends,
    }
}

/// One backend's run: busy until `frames` are presented, then idle.
struct Run {
    ui: Embedded,
    shade: Signal<u32>,
    started: Instant,
    busy: Option<(Duration, u64)>,
    idle_from: Option<(Instant, u64)>,
}

struct Bench {
    options: Options,
    next: usize,
    run: Option<Run>,
}

impl Bench {
    fn start(&mut self, event_loop: &ActiveEventLoop) {
        let Some(&backend) = self.options.backends.get(self.next) else {
            event_loop.exit();
            return;
        };
        self.next += 1;
        let (w, h) = self.options.size;
        let attributes = winit::window::Window::default_attributes()
            .with_title("Lipos: bench_present")
            .with_inner_size(PhysicalSize::new(w, h));
        let window = Rc::new(event_loop.create_window(attributes).expect("a window"));
        let scale = window.scale_factor() as f32;
        let shade = Signal::new(0u32);
        let fill = shade.map(|n| {
            let v = (n % 200) as u8 + 30;
            Paint::from(Color::rgb(v, 255 - v, 128))
        });
        let ui = Embedded::with_backend(
            window,
            move |renderer| {
                // A still band on top (orientation check), the rest changing;
                // sizes are logical pixels.
                let (w, h) = (w as f32 / scale, h as f32 / scale);
                let band = Decoration::new(Space::new(w, h / 8.0))
                    .background(Paint::from(Color::rgb(200, 30, 30)));
                let changing = Decoration::new(Space::new(w, h - h / 8.0)).background(fill);
                App::new(lipos::column![band, changing], renderer)
            },
            backend,
            || {},
        )
        .expect("an embedded app");
        ui.window().request_redraw();
        self.run = Some(Run {
            ui,
            shade,
            started: Instant::now(),
            busy: None,
            idle_from: None,
        });
    }

    fn report(&mut self, event_loop: &ActiveEventLoop) {
        let Some(run) = self.run.take() else { return };
        let (busy, frames) = run.busy.unwrap_or_default();
        let idle = run.idle_from.map_or(0, |(_, at)| run.ui.presented() - at);
        let size = run.ui.window().inner_size();
        let fps = frames as f64 / busy.as_secs_f64().max(1e-9);
        println!(
            "bench_present: {:?} {}x{}: {frames} frames in {} ms = {fps:.1} fps; idle {} s: {idle} frames presented",
            run.ui.backend(),
            size.width,
            size.height,
            busy.as_millis(),
            self.options.idle.as_secs(),
        );
        drop(run);
        self.start(event_loop);
    }
}

impl ApplicationHandler for Bench {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.run.is_none() && self.next == 0 {
            self.start(event_loop);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let frames = self.options.frames;
        let Some(run) = &mut self.run else { return };
        if let Err(e) = run.ui.handle_event(&event) {
            eprintln!("bench_present: {e}");
            event_loop.exit();
            return;
        }
        if !matches!(event, WindowEvent::RedrawRequested) || run.busy.is_some() {
            return;
        }
        if run.ui.presented() >= u64::from(frames) {
            run.busy = Some((run.started.elapsed(), run.ui.presented()));
            run.idle_from = Some((Instant::now(), run.ui.presented()));
        } else {
            run.shade.update(|n| *n += 1);
            run.ui.window().request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let idle = self.options.idle;
        let Some(run) = &mut self.run else { return };
        let next = run.ui.about_to_wait();
        match run.idle_from {
            Some((from, _)) if from.elapsed() >= idle => self.report(event_loop),
            Some((from, _)) => event_loop.set_control_flow(ControlFlow::WaitUntil(from + idle)),
            None => {
                event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil))
            }
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("an event loop");
    let mut bench = Bench {
        options: options(),
        next: 0,
        run: None,
    };
    event_loop.run_app(&mut bench).expect("the loop");
}
