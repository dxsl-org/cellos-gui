// SPDX-License-Identifier: MIT
//! Robot Dashboard — ViUI v2 demo Cell.
//!
//! Displays live simulated sensor data (battery, CPU, motor temperature) via
//! AnimatedSignal-driven ProgressBars, interactive sliders for speed/gain
//! control, start/stop buttons, and a scrolling event log ListView.
//!
//! Layout:
//! ```text
//! ┌──────────────┬──────────────────────────────┐
//! │ SENSORS      │  CONTROLS                    │
//! │ Battery XX%  │  Speed  [slider]  0.5        │
//! │ [ProgressBar]│  Gain   [slider]  0.3        │
//! │ CPU XX%      │  [  STOP  ]  [  START  ]     │
//! │ [ProgressBar]│                              │
//! │ Motor XXC    │                              │
//! │ [ProgressBar]│                              │
//! └──────────────┴──────────────────────────────┘
//! EVENT LOG
//! [ListView scrolling log]
//! ```
//!
//! ## Signal ownership contract
//!
//! `AnimatedSignal` is NOT Clone.  For each animated sensor:
//! 1. Call `.signal()` to clone the inner `Signal<f32>` while `AnimatedSignal`
//!    is still owned.
//! 2. Pass that `Signal<f32>` clone to widgets.
//! 3. Move the `AnimatedSignal` into `app.add_animation(Box::new(...))`.
//!
//! Derived text is a `Signal::map(...)` handed straight to `text(..)`; the
//! label keeps the derivation alive for as long as it exists.
//!
//! ## unsafe_code note
//!
//! The `main` symbol comes from `ostd::cell_main!`, whose expansion carries the
//! `#[no_mangle]` the ELF loader needs without tripping `forbid(unsafe_code)`
//! (see `libs/ostd/src/entry.rs`).  All logic here and in `sim.rs` is unsafe-free.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;
extern crate ostd;

use alloc::{boxed::Box, string::String, vec::Vec};

use display_proto::PixelFormat;

use viui::{
    animation::AnimatedSignal,
    event::Event,
    managed_surface::{ClosePolicy, ManagedSurfaceApp, ManagedTick},
    prelude::*,
};

use ostd::{
    display::{wait_for_compositor, ViSurface},
    syscall::{sys_get_time, sys_heartbeat, sys_yield},
    MTIME_TICKS_PER_MS,
};
use viui_raster::icons::LineIcon;

mod sim;
use sim::{SimState, SIM_TICK_MS};

const DISPLAY_W: u32 = 800;
const DISPLAY_H: u32 = 480;

#[cfg(target_os = "none")]
ostd::declare_custom_heap!(4 * 1024 * 1024);

// ─── Entry ────────────────────────────────────────────────────────────────────

ostd::cell_main!(extern "C" cell_main);

fn cell_main() {
    #[cfg(target_os = "none")]
    init_custom_heap();
    ostd::io::println("[robot-dashboard] starting");

    // ── Surface + renderer ────────────────────────────────────────────────────
    let comp_tid = wait_for_compositor();
    let surf = match ViSurface::create(comp_tid, DISPLAY_W, DISPLAY_H, PixelFormat::Bgra8888) {
        Ok(s) => s,
        Err(_) => {
            ostd::io::println("[robot-dashboard] ERROR: could not create surface");
            ostd::syscall::sys_exit(1);
        }
    };
    if surf.set_icon(LineIcon::Dashboard as u8).is_err() {
        ostd::io::println("[robot-dashboard] set_icon failed; Cell Tab keeps the generic icon");
    }

    // Register this cell to receive keyboard and mouse events.
    // Retry until the input service grants focus — it may not be registered yet
    // at the instant we spawn (boot race between init spawning input and dashboard).
    while !viui::input_bridge::request_input_focus() {
        ostd::task::yield_now();
    }
    ostd::io::println("[robot-dashboard] input focus granted");

    // ── Animated sensor signals ───────────────────────────────────────────────
    // AnimatedSignal is NOT Clone: extract inner Signal before moving into app.
    let battery_anim = AnimatedSignal::new(1.0_f32);
    let cpu_anim = AnimatedSignal::new(0.2_f32);
    let motor_anim = AnimatedSignal::new(0.2_f32);

    // Signal<f32> clones shared with widgets; the loop writes through them
    // directly (bypassing the AnimatedSignal tween for demo clarity).
    let sensors = Sensors {
        battery: battery_anim.signal(),
        cpu: cpu_anim.signal(),
        motor: motor_anim.signal(),
    };
    let (battery_w, cpu_w, motor_w) = (
        sensors.battery.clone(),
        sensors.cpu.clone(),
        sensors.motor.clone(),
    );

    // ── Control signals ───────────────────────────────────────────────────────
    let controls = Controls {
        speed: Signal::new(0.5_f32),
        gain: Signal::new(0.3_f32),
        running: Signal::new(true),
    };
    let log_sig: Signal<Vec<String>> = Signal::new(Vec::new());
    let log_w = log_sig.clone();

    // ── Build widget tree ─────────────────────────────────────────────────────
    let root = build_layout(sensors, controls, log_sig);

    // ── Assemble the managed ViApp ────────────────────────────────────────────
    // It follows the window's size, minimize and close like every ViUI window.
    let mut app = ManagedSurfaceApp::new(Box::new(root), surf);
    app.set_close_policy(ClosePolicy::Accept);
    app.app_mut().add_animation(Box::new(battery_anim));
    app.app_mut().add_animation(Box::new(cpu_anim));
    app.app_mut().add_animation(Box::new(motor_anim));

    // ── Main loop ─────────────────────────────────────────────────────────────
    let mut sim = SimState::new();
    let mut last_sim = sys_get_time();
    let mut last_frame = last_sim;
    let tick_interval = SIM_TICK_MS * MTIME_TICKS_PER_MS;

    // Render at ~30 fps (33 ms between frames).
    const FRAME_INTERVAL: u64 = 33 * MTIME_TICKS_PER_MS;

    // Accumulate input events across loop iterations so events collected in a
    // non-frame iteration are not lost before tick_with_dt processes them.
    let mut pending_events: Vec<Event> = Vec::new();
    // One-shot marker: proves the input event path (VirtIO → input service →
    // focused viui app) reached this cell. Logged once so it never spams the
    // shared console on subsequent keystrokes (see input dispatcher's no-spam note).
    let mut input_event_logged = false;
    let mut pointer_press_logged = false;

    loop {
        // Heartbeat: disable hung-detector (0 = no deadline).
        sys_heartbeat(0);

        let now = sys_get_time();

        // ── Sim tick ─────────────────────────────────────────────────────────
        if now.wrapping_sub(last_sim) >= tick_interval {
            last_sim = now;
            sim.tick();

            // Push sensor values directly (bypass animation tween for demo clarity).
            battery_w.set(sim.battery);
            cpu_w.set(sim.cpu);
            motor_w.set(sim.motor_temp);

            // Drain log events.
            while let Some(line) = sim.pop_log_event() {
                log_w.update(|v| {
                    v.push(line.clone());
                    // Keep the log bounded to 200 entries.
                    if v.len() > 200 {
                        v.remove(0);
                    }
                });
            }
        }

        // ── Input collection ─────────────────────────────────────────────────
        // Drain the IPC queue every iteration and accumulate into pending_events.
        // Events must not be discarded in non-frame iterations — a Tab or button
        // press arriving between frame ticks would otherwise be silently lost.
        {
            let collected = viui::input_bridge::collect_input_events(32);
            if !input_event_logged && !collected.is_empty() {
                input_event_logged = true;
                ostd::io::println("[robot-dashboard] input event received");
            }
            if !pointer_press_logged
                && collected
                    .iter()
                    .any(|event| matches!(event, Event::MousePress { .. }))
            {
                pointer_press_logged = true;
                ostd::io::println("[robot-dashboard] pointer press received");
            }
            pending_events.extend(collected);
        }

        // ── Render tick ──────────────────────────────────────────────────────
        if now.wrapping_sub(last_frame) >= FRAME_INTERVAL {
            let dt_ms = (now.wrapping_sub(last_frame) / MTIME_TICKS_PER_MS) as u32;
            last_frame = now;
            let tick = app.tick_with_dt(&pending_events, dt_ms);
            pending_events.clear();
            if tick == ManagedTick::Closed {
                ostd::io::println("[robot-dashboard] window closed; exiting");
                app.shutdown();
                ostd::syscall::sys_exit(0);
            }
        }

        // Yield to avoid busy-spinning the CPU.
        sys_yield();
    }
}

// ─── Layout builder ───────────────────────────────────────────────────────────
//
// Separated from main() to keep each function under 200 lines.

/// Sensor readings in `[0.0, 1.0]`, written by the simulation loop.
struct Sensors {
    battery: Signal<f32>,
    cpu: Signal<f32>,
    motor: Signal<f32>,
}

/// Operator inputs.
struct Controls {
    speed: Signal<f32>,
    gain: Signal<f32>,
    running: Signal<bool>,
}

fn percent(label: &'static str, signal: &Signal<f32>) -> Computed<String> {
    signal.map(move |v| alloc::format!("{label} {:.0}%", v * 100.0))
}

/// `name`, a slider over `value`, and the value as text.
fn slider_row(name: &'static str, value: &Signal<f32>) -> impl ViNode {
    flex_row()
        .gap(8.0)
        .child(text(name))
        .flex_child(slider(value), 1.0)
        .child(text(value.map(|v| alloc::format!("{v:.2}"))))
}

fn build_layout(sensors: Sensors, controls: Controls, log: Signal<Vec<String>>) -> impl ViNode {
    let motor_text = sensors
        .motor
        .map(|v| alloc::format!("Motor {:.0}C", 20.0 + v * 80.0));
    let sensor_column = viui::column![
        text("SENSORS"),
        text(percent("Battery", &sensors.battery)),
        progress(sensors.battery).with_label(),
        text(percent("CPU", &sensors.cpu)),
        progress(sensors.cpu).with_label(),
        text(motor_text),
        progress(sensors.motor).with_label(),
    ]
    .spacing(6.0)
    .padding(8.0);

    let (stop, start) = (controls.running.clone(), controls.running.clone());
    let buttons = flex_row()
        .gap(12.0)
        .child(button("STOP").on_click(move || {
            stop.set(false);
            ostd::io::println("[robot-dashboard] STOP clicked");
        }))
        .child(button("START").on_click(move || {
            start.set(true);
            ostd::io::println("[robot-dashboard] START clicked");
        }));
    let status = controls
        .running
        .map(|r| String::from(if *r { "RUNNING" } else { "STOPPED" }));
    let control_column = viui::column![
        text("CONTROLS"),
        slider_row("Speed", &controls.speed),
        slider_row("Gain", &controls.gain),
        buttons,
        text(status),
    ]
    .spacing(10.0)
    .padding(8.0);

    let top_row = flex_row()
        .gap(16.0)
        .padding(8.0)
        .flex_child(sensor_column, 1.0)
        .flex_child(control_column, 1.0);

    let log_section = viui::column![text("EVENT LOG"), list(log).item_height(22.0)]
        .spacing(4.0)
        .padding(8.0);

    viui::column![top_row, log_section].spacing(8.0)
}
