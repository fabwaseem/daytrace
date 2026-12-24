// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Windows 11 shows its snap layouts only over something that says it is a
//! maximise button. A web page cannot say that, so a small invisible window sits
//! over ours and answers for it. Windows Terminal does the same.

use std::sync::atomic::{AtomicIsize, Ordering};

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GWLP_USERDATA, GetWindowLongPtrW, HTMAXBUTTON, HWND_TOP,
    IDC_ARROW, LWA_ALPHA, LoadCursorW, RegisterClassW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN,
    WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
    WS_EX_LAYERED, WS_EX_NOPARENTNOTIFY, WS_VISIBLE,
};
use windows::core::w;

static OVERLAY: AtomicIsize = AtomicIsize::new(0);

/// Physical pixels inside the window's client area. Call on the main thread.
pub fn place(win: &WebviewWindow, x: i32, y: i32, width: i32, height: i32) {
    let Ok(parent) = win.hwnd() else { return };
    let parent = HWND(parent.0);
    let mut hwnd = OVERLAY.load(Ordering::SeqCst);
    // SAFETY: runs on the thread that owns the parent window. The boxed handle is
    // freed in WM_NCDESTROY, which Windows sends when the parent goes away.
    unsafe {
        if hwnd == 0 {
            let Ok(module) = GetModuleHandleW(None) else {
                return;
            };
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module.into(),
                lpszClassName: w!("DaytraceMaximizeArea"),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            // Fails harmlessly when a reopened window registers it again.
            RegisterClassW(&raw const class);
            let made = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOPARENTNOTIFY,
                w!("DaytraceMaximizeArea"),
                None,
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                x,
                y,
                width,
                height,
                Some(parent),
                None,
                Some(module.into()),
                None,
            );
            let h = match made {
                Ok(h) => h,
                Err(e) => {
                    tracing::warn!("no snap layouts on the maximise button: {e}");
                    return;
                }
            };
            // Nearly clear: a fully clear window would not get the mouse.
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA);
            let app = Box::into_raw(Box::new(win.app_handle().clone()));
            SetWindowLongPtrW(h, GWLP_USERDATA, app as isize);
            hwnd = h.0 as isize;
            OVERLAY.store(hwnd, Ordering::SeqCst);
        }
        let _ = SetWindowPos(
            HWND(hwnd as *mut core::ffi::c_void),
            Some(HWND_TOP),
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

fn tell(hwnd: HWND, event: &str) {
    // SAFETY: the pointer is either null or the box stored in `place`.
    let app = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const AppHandle).as_ref() };
    if let Some(app) = app {
        let _ = app.emit("maximize-button", event);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => return LRESULT(HTMAXBUTTON as isize),
        WM_NCMOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: `t` is valid for the call.
            let _ = unsafe { TrackMouseEvent(&raw mut t) };
            tell(hwnd, "enter");
        }
        WM_NCMOUSELEAVE | WM_MOUSELEAVE => tell(hwnd, "leave"),
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => return LRESULT(0),
        WM_NCLBUTTONUP => {
            tell(hwnd, "click");
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            OVERLAY.store(0, Ordering::SeqCst);
            // SAFETY: takes back the box stored in `place`, once.
            unsafe {
                let p = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut AppHandle;
                if !p.is_null() {
                    drop(Box::from_raw(p));
                }
            }
        }
        _ => {}
    }
    // SAFETY: default handling with the arguments we were given.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}
