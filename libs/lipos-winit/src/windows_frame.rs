// SPDX-License-Identifier: MIT OR Apache-2.0
//! Windows: where an undecorated window keeps the strip of frame that buys
//! it the system shadow.
//!
//! winit gives an undecorated window with a shadow a 1-pixel non-client
//! strip along its top (`WM_NCCALCSIZE` moves the client area down by one).
//! While that strip is there, Windows 11 does not open the snap layouts
//! flyout over a self-drawn maximize button, however the button hit-tests
//! (`HTMAXBUTTON`); maximized windows have no strip and do get the flyout.
//! Moving the strip to the bottom edge keeps the shadow, the rounded
//! corners and the border, and lets the flyout open. The client area keeps
//! the window's full size (winit sizes undecorated windows as client = outer):
//! it is moved up one pixel instead, so its top row lies off the window the
//! way winit's moved-down client area loses its bottom row.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Shell::DefSubclassProc;
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, NCCALCSIZE_PARAMS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER,
};

/// `WM_NCCALCSIZE` with a non-zero `wparam`: the window procedure behind
/// ours decides, then a client area it moved down by exactly one pixel (the
/// shadow strip on top) is moved up by one pixel from the proposed rectangle
/// instead (the strip at the bottom, the size unchanged). Any other answer
/// (decorated, maximized, no shadow) is kept as it is.
///
/// # Safety
/// `lparam` must be the `NCCALCSIZE_PARAMS` pointer of a `WM_NCCALCSIZE`
/// message with a non-zero `wparam`, sent to `hwnd`, a window our subclass
/// is installed on.
pub(crate) unsafe fn calc_size(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let params = lparam.0 as *mut NCCALCSIZE_PARAMS;
    // SAFETY: the caller's contract: a valid, writable NCCALCSIZE_PARAMS.
    let proposed = unsafe { (*params).rgrc[0] };
    // SAFETY: forwarding the message, unchanged, to the next procedure.
    let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    // SAFETY: as above; the next procedure has written its answer.
    let client = unsafe { &mut (*params).rgrc[0] };
    if moved_down_one(&proposed, client) {
        *client = moved_up_one(&proposed);
    }
    result
}

/// Whether `client` is `proposed` moved down by one pixel: winit's shadow
/// strip on top.
fn moved_down_one(proposed: &RECT, client: &RECT) -> bool {
    client.left == proposed.left
        && client.right == proposed.right
        && client.top == proposed.top + 1
        && client.bottom == proposed.bottom + 1
}

/// `proposed` moved up by one pixel: same size, strip at the bottom.
fn moved_up_one(proposed: &RECT) -> RECT {
    RECT {
        top: proposed.top - 1,
        bottom: proposed.bottom - 1,
        ..*proposed
    }
}

/// Have Windows ask the window for its frame again (after our subclass was
/// installed on a window already shown).
pub(crate) fn refresh(hwnd: HWND) {
    let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: a plain frame refresh of the live window, on its thread.
    let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, 0, 0, flags) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROPOSED: RECT = RECT {
        left: 100,
        top: 50,
        right: 550,
        bottom: 400,
    };

    #[test]
    fn only_the_shadow_strip_is_recognised() {
        let strip = RECT {
            top: 51,
            bottom: 401,
            ..PROPOSED
        };
        assert!(moved_down_one(&PROPOSED, &strip));
        assert!(
            !moved_down_one(&PROPOSED, &PROPOSED),
            "no shadow: whole window"
        );
        let framed = RECT {
            left: 108,
            top: 81,
            right: 542,
            bottom: 392,
        };
        assert!(!moved_down_one(&PROPOSED, &framed), "a system frame");
    }

    #[test]
    fn the_strip_moves_to_the_bottom_without_resizing_the_client() {
        let up = moved_up_one(&PROPOSED);
        assert_eq!(
            (up.right - up.left, up.bottom - up.top),
            (
                PROPOSED.right - PROPOSED.left,
                PROPOSED.bottom - PROPOSED.top
            ),
            "winit sizes an undecorated window as client = outer"
        );
        assert_eq!(up.bottom, PROPOSED.bottom - 1, "the last row is frame");
    }
}
