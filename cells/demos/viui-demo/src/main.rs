#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;
extern crate ostd;

use display_proto::PixelFormat;
use lipos::event::{Event, KeyCode};
use lipos::text::{FontId, Fonts};
use lipos::App;
use lipos_cellos::{
    input::collect_input_events,
    managed_surface::{ManagedSurfaceApp, ManagedTick},
};
use lipos_raster::icons::LineIcon;
use ostd::{
    display::{wait_for_compositor, ViSurface},
    syscall::sys_exit,
    task::yield_now,
};

// Counter is generated from counter.lipos by lipos-build into OUT_DIR
// (`lipos.rs` includes every compiled file).
include!(concat!(env!("OUT_DIR"), "/lipos.rs"));

abi::declare_syscalls![
    Log,
    GrantRegister,
    GrantShare,
    GrantSlice,
    GrantUnregister,
    Send,
    SendGather,
    Recv,
    TryRecv,
    LookupServiceBound,
    GetTime,
];

const DISPLAY_W: u32 = 640;
const DISPLAY_H: u32 = 400;
const SURFACE_X: i32 = 80;
const SURFACE_Y: i32 = 80;

#[cfg(target_os = "none")]
ostd::declare_custom_heap!(4 * 1024 * 1024);

ostd::cell_main!(cell_main);

fn cell_main() {
    #[cfg(target_os = "none")]
    init_custom_heap();
    ostd::io::println("[viui-demo] starting managed Counter surface");

    let compositor_tid = wait_for_compositor();
    let surface =
        match ViSurface::create(compositor_tid, DISPLAY_W, DISPLAY_H, PixelFormat::Bgra8888) {
            Ok(surface) => surface,
            Err(_) => {
                ostd::io::println("[viui-demo] ERROR: could not create surface");
                sys_exit(1);
            }
        };
    if surface.set_title("Lipos Counter").is_err() {
        ostd::io::println("[viui-demo] ERROR: could not set surface title");
        sys_exit(1);
    }
    if surface.set_icon(LineIcon::Counter as u8).is_err() {
        ostd::io::println("[viui-demo] set_icon failed; Cell Tab keeps the generic icon");
    }
    surface.move_to(SURFACE_X, SURFACE_Y);

    let counter = Counter::new();
    let count_for_log = counter.count.clone();
    let _count_log = counter.count.subscribe(move || {
        let count = *count_for_log.get();
        ostd::io::println(&alloc::format!("[viui-demo] count={count}"));
    });
    let mut ready = false;
    // The counter draws only the regular UI face; link no other.
    let fonts =
        Fonts::with_faces(&[(FontId::UI, lipos_fonts::INTER_REGULAR)]).expect("bundled font");
    let mut app = ManagedSurfaceApp::from_app(surface, |renderer| {
        App::with_fonts(counter, renderer, fonts)
    });
    app.accept_close_requests(true);

    loop {
        let events = collect_input_events(16);
        for event in &events {
            if let Event::KeyPress {
                key: KeyCode::Enter,
                ..
            } = event
            {
                ostd::io::println("[viui-demo] key=Enter");
            }
        }
        match app.tick(&events) {
            ManagedTick::Closed => {
                ostd::io::println("[viui-demo] close request accepted");
                app.shutdown();
                sys_exit(0);
            }
            ManagedTick::Rendered if !ready => {
                ready = true;
                ostd::io::println("[viui-demo] managed surface ready count=0");
            }
            ManagedTick::Rendered | ManagedTick::Idle => {}
        }
        yield_now();
    }
}
