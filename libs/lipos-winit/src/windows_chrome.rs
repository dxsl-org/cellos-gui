// SPDX-License-Identifier: MIT OR Apache-2.0
//! Windows: a self-drawn frame the system treats as its own. A window
//! subclass answers `WM_NCHITTEST` from the regions the app's chrome widgets
//! reported (`Platform::set_chrome_regions`): the caption drags with Aero
//! Snap and maximizes on a double click, the edges resize, and the maximize
//! button reports `HTMAXBUTTON`, which shows the Windows 11 snap layouts
//! flyout. Mouse messages over that button arrive non-client, so they are
//! sent back as client messages for the app's button to hover and click.
//! The shadow's strip of frame moves to the bottom edge
//! ([`windows_frame`](crate::windows_frame)), where it does not keep that
//! flyout closed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use lipos::layout::Rect;
use lipos::ChromeRegions;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetMessagePos, IsZoomed, SendMessageW, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
    HTCAPTION, HTLEFT, HTMAXBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
    WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The regions, shared by the platform (which updates them) and the
/// subclass (which reads them at each hit test).
pub(crate) type Regions = Rc<RefCell<ChromeRegions>>;

/// What the subclass keeps per window.
struct State {
    regions: Regions,
    /// The pointer is over the maximize button (the app was told it is).
    over_max: Cell<bool>,
}

/// `WM_MOUSELEAVE` (in `Win32_UI_Controls`, a feature this one constant
/// does not justify).
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Identifies our subclass on the window.
const SUBCLASS_ID: usize = 0x4c69_706f;

/// Subclass `window` to hit-test from `regions`; `false` if it could not
/// (no Win32 handle, or the system refused).
pub(crate) fn install(window: &winit::window::Window, regions: Regions) -> bool {
    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return false;
    };
    let hwnd = HWND(win32.hwnd.get() as *mut core::ffi::c_void);
    let state = State {
        regions,
        over_max: Cell::new(false),
    };
    let data = Box::into_raw(Box::new(state)) as usize;
    // SAFETY: `hwnd` is the live window winit created on this thread, which
    // runs its message loop; `data` points at a leaked `Box<State>` that
    // `subclass` frees on `WM_NCDESTROY` (or we free right here on failure).
    let installed = unsafe { SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, data) }.as_bool();
    if installed {
        crate::windows_frame::refresh(hwnd);
    } else {
        // SAFETY: the subclass was not installed, so nothing else owns `data`.
        drop(unsafe { Box::from_raw(data as *mut State) });
    }
    installed
}

/// The cursor position in `lparam` (screen coordinates) in client pixels.
fn client_point(hwnd: HWND, lparam: LPARAM) -> POINT {
    let mut p = POINT {
        x: (lparam.0 & 0xffff) as i16 as i32,
        y: ((lparam.0 >> 16) & 0xffff) as i16 as i32,
    };
    // SAFETY: `hwnd` is the window this message is for; `p` is a valid POINT.
    let _ = unsafe { ScreenToClient(hwnd, &mut p) };
    p
}

/// What the point `p` (client pixels) is, from `regions` (logical pixels);
/// `None` leaves it to the default (client area).
fn hit(hwnd: HWND, p: POINT, regions: &ChromeRegions) -> Option<u32> {
    // SAFETY: plain queries on the live window this message is for.
    let (dpi, zoomed) = unsafe { (GetDpiForWindow(hwnd), IsZoomed(hwnd).as_bool()) };
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let (x, y) = (p.x as f32 / scale, p.y as f32 / scale);
    let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
    let border = regions.resize_border;
    if !zoomed && border > 0.0 {
        let mut client = RECT::default();
        // SAFETY: `client` is a valid RECT for the live window.
        if unsafe { GetClientRect(hwnd, &mut client) }.is_ok() {
            let (w, h) = (client.right as f32 / scale, client.bottom as f32 / scale);
            let (left, right) = (x < border, x >= w - border);
            let (top, bottom) = (y < border, y >= h - border);
            let edge = match (top, bottom, left, right) {
                (true, _, true, _) => Some(HTTOPLEFT),
                (true, _, _, true) => Some(HTTOPRIGHT),
                (_, true, true, _) => Some(HTBOTTOMLEFT),
                (_, true, _, true) => Some(HTBOTTOMRIGHT),
                (true, ..) => Some(HTTOP),
                (_, true, ..) => Some(HTBOTTOM),
                (_, _, true, _) => Some(HTLEFT),
                (_, _, _, true) => Some(HTRIGHT),
                _ => None,
            };
            if edge.is_some() {
                return edge;
            }
        }
    }
    if regions.maximize_button.as_ref().is_some_and(inside) {
        return Some(HTMAXBUTTON);
    }
    let on_button = [regions.minimize_button, regions.close_button]
        .iter()
        .flatten()
        .any(inside);
    if !on_button && regions.caption.iter().any(inside) {
        return Some(HTCAPTION);
    }
    None
}

/// What is under the cursor now (from the position of the message being
/// handled).
fn hit_now(hwnd: HWND, regions: &ChromeRegions) -> Option<u32> {
    // SAFETY: a plain query of the current message's cursor position.
    let packed = unsafe { GetMessagePos() };
    let p = client_point(hwnd, LPARAM(packed as i32 as isize));
    hit(hwnd, p, regions)
}

/// Whether the cursor (as of the message being handled) is over the
/// window's client rectangle.
fn in_client(hwnd: HWND) -> bool {
    // SAFETY: plain queries on the live window this message is for.
    let packed = unsafe { GetMessagePos() };
    let p = client_point(hwnd, LPARAM(packed as i32 as isize));
    let mut client = RECT::default();
    // SAFETY: `client` is a valid RECT.
    unsafe { GetClientRect(hwnd, &mut client) }.is_ok()
        && p.x >= 0
        && p.y >= 0
        && p.x < client.right
        && p.y < client.bottom
}

/// Tell the app the pointer left (its maximize button).
fn send_leave(hwnd: HWND) {
    // SAFETY: a synchronous message to our own window, on its thread.
    unsafe { SendMessageW(hwnd, WM_MOUSELEAVE, Some(WPARAM(0)), Some(LPARAM(0))) };
}

/// The client message standing for a non-client mouse message.
fn as_client(msg: u32) -> u32 {
    match msg {
        WM_NCMOUSEMOVE => WM_MOUSEMOVE,
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => WM_LBUTTONDOWN,
        _ => WM_LBUTTONUP,
    }
}

/// The window procedure in front of winit's.
///
/// # Safety
/// Called by Windows for a window [`install`] subclassed: `data` is the
/// `Box<State>` pointer given there, alive until `WM_NCDESTROY`.
unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: see the function's contract; the box outlives every message
    // before `WM_NCDESTROY`, and this thread is the only one using it.
    let state = unsafe { &*(data as *const State) };
    match msg {
        // SAFETY: a `WM_NCCALCSIZE` with a non-zero `wparam` for this
        // subclassed window carries its NCCALCSIZE_PARAMS.
        WM_NCCALCSIZE if wparam.0 != 0 => {
            return unsafe { crate::windows_frame::calc_size(hwnd, msg, wparam, lparam) };
        }
        WM_NCHITTEST => {
            let p = client_point(hwnd, lparam);
            if let Some(code) = hit(hwnd, p, &state.regions.borrow()) {
                return LRESULT(code as isize);
            }
        }
        // winit tracks the client area: over the maximize button (non-client)
        // its tracking ends at once and it would report the pointer gone just
        // as our forwarded moves arrive. Keep that leave from it.
        WM_MOUSELEAVE if hit_now(hwnd, &state.regions.borrow()) == Some(HTMAXBUTTON) => {
            return LRESULT(0);
        }
        // Off the button onto the caption: still non-client, so no leave
        // message comes; the app hears it from us.
        WM_NCMOUSEMOVE if wparam.0 as u32 != HTMAXBUTTON && state.over_max.replace(false) => {
            send_leave(hwnd);
        }
        WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP | WM_NCLBUTTONDBLCLK
            if wparam.0 as u32 == HTMAXBUTTON =>
        {
            if msg == WM_NCMOUSEMOVE {
                state.over_max.set(true);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: `track` is a valid, initialised TRACKMOUSEEVENT.
                let _ = unsafe { TrackMouseEvent(&mut track) };
            }
            let p = client_point(hwnd, lparam);
            let packed = ((p.y & 0xffff) << 16) | (p.x & 0xffff);
            // SAFETY: a synchronous message to our own window, on its thread.
            unsafe {
                SendMessageW(
                    hwnd,
                    as_client(msg),
                    Some(WPARAM(0)),
                    Some(LPARAM(packed as isize)),
                )
            };
            // Handled: the default would track its own (absent) button.
            return LRESULT(0);
        }
        WM_NCMOUSELEAVE => {
            // Left the window (or entered the client area, which reports
            // itself): the app sees the pointer leave its button.
            let into_client = in_client(hwnd) && hit_now(hwnd, &state.regions.borrow()).is_none();
            if state.over_max.replace(false) && !into_client {
                send_leave(hwnd);
            }
        }
        WM_NCDESTROY => {
            // SAFETY: the window is going away: unhook, then free the box
            // `install` leaked; no message reaches `subclass` after this.
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
                drop(Box::from_raw(data as *mut State));
            }
            // SAFETY: forwarding the message we were given.
            return unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
        }
        _ => {}
    }
    // SAFETY: forwarding the message we were given to the next procedure.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
