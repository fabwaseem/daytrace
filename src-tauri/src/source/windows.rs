// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Reads the front window, idle time and lock state from Windows. Polling once a
//! second costs less than hooks and cannot miss an event it depends on.
//!
//! Not read, ever: keystrokes, mouse positions, screen contents, page contents.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory, WTSINFOEXW,
    WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::WindowsProgramming::{QueryInterruptTime, QueryUnbiasedInterruptTime};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};
use windows::core::{BOOL, HSTRING, PWSTR};

use super::{ActivitySource, Browsers, Sighting};
use crate::core::engine::Stamp;
use crate::core::privacy::{PRIVATE_MARKS, RawFocus, host_of};

const BROWSERS: &[&str] = &[
    "chrome.exe", "msedge.exe", "brave.exe", "vivaldi.exe", "opera.exe", "firefox.exe",
];
/// Windows Store apps are hosted by this process; the real one owns a child.
const FRAME_HOST: &str = "applicationframehost.exe";

#[derive(Clone)]
struct Program {
    exe: String,
    name: String,
}

pub struct WindowsSource {
    programs: HashMap<u32, Program>,
    names: HashMap<String, String>,
    ticks: u64,
    locked: bool,
    address: Option<AddressReader>,
    /// Test hook: ignore every window that does not belong to these processes.
    only: Option<Vec<u32>>,
}

impl WindowsSource {
    pub fn new() -> Self {
        let only = std::env::var("DAYTRACE_ONLY_PIDS")
            .ok()
            .map(|v| v.split(',').filter_map(|p| p.trim().parse().ok()).collect());
        Self {
            programs: HashMap::new(),
            names: HashMap::new(),
            ticks: 0,
            locked: false,
            address: None,
            only,
        }
    }

    fn program(&mut self, pid: u32) -> Option<Program> {
        if let Some(p) = self.programs.get(&pid) {
            return Some(p.clone());
        }
        let path = image_path(pid)?;
        let exe = Path::new(&path)
            .file_name()?
            .to_string_lossy()
            .to_lowercase();
        let name = self
            .names
            .entry(path.clone())
            .or_insert_with(|| {
                description(&path).unwrap_or_else(|| {
                    Path::new(&path)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default()
                })
            })
            .clone();
        let p = Program { exe, name };
        self.programs.insert(pid, p.clone());
        Some(p)
    }

    fn focus(&mut self, browsers: Browsers) -> Option<RawFocus> {
        // SAFETY: no arguments; a null result is handled.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = pid_of(hwnd);
        if self.only.as_ref().is_some_and(|o| !o.contains(&pid)) {
            return None;
        }
        let mut program = self.program(pid)?;
        if program.exe == FRAME_HOST
            && let Some(child) = hosted_pid(hwnd, pid)
        {
            pid = child;
            program = self.program(pid)?;
        }
        if program.exe == "lockapp.exe" {
            self.locked = true;
            return None;
        }
        let mut title = window_title(hwnd);
        let (mut domain, mut private_window) = (None, false);
        if browsers != Browsers::Skip && BROWSERS.contains(&program.exe.as_str()) {
            let reader = self.address.get_or_insert_with(AddressReader::start);
            match reader.lookup(hwnd, &title, browsers == Browsers::ReadDomain) {
                Some(p) => (domain, private_window) = (p.host, p.private),
                // It could be a private window, so its title stays out until we know.
                None => title.clear(),
            }
        }
        Some(RawFocus {
            app: program.exe,
            app_name: program.name,
            title,
            domain,
            private_window,
        })
    }
}

impl Default for WindowsSource {
    fn default() -> Self {
        Self::new()
    }
}

impl ActivitySource for WindowsSource {
    fn look(&mut self, browsers: Browsers) -> Sighting {
        self.ticks += 1;
        // Process ids are reused, so do not trust the cache for long.
        if self.ticks.is_multiple_of(300) {
            self.programs.clear();
        }
        if browsers == Browsers::Skip {
            self.address = None;
        }
        self.locked = session_locked().unwrap_or(false);
        let focus = if self.locked {
            None
        } else {
            self.focus(browsers)
        };
        Sighting {
            at: stamp(),
            idle_ms: idle_ms(),
            locked: self.locked,
            focus,
        }
    }

    fn name(&self) -> &'static str {
        "windows"
    }
}

fn stamp() -> Stamp {
    let mut unbiased = 0u64;
    // SAFETY: both only fill in a number.
    let boot = unsafe { QueryInterruptTime() };
    let awake = if unsafe { QueryUnbiasedInterruptTime(&raw mut unbiased) }.as_bool() {
        unbiased
    } else {
        boot
    };
    let ms = |t: u64| i64::try_from(t / 10_000).unwrap_or(i64::MAX);
    Stamp {
        wall: jiff::Timestamp::now().as_millisecond(),
        boot: ms(boot),
        awake: ms(awake),
    }
}

fn idle_ms() -> i64 {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a valid, correctly sized structure.
    unsafe {
        if !GetLastInputInfo(&raw mut info).as_bool() {
            return 0;
        }
        // Both counters wrap after 49.7 days; the difference stays right.
        i64::from(GetTickCount().wrapping_sub(info.dwTime))
    }
}

fn session_locked() -> Option<bool> {
    let mut buf = PWSTR::null();
    let mut len = 0u32;
    // SAFETY: Windows allocates the buffer; it is checked and freed below.
    unsafe {
        WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &raw mut buf,
            &raw mut len,
        )
        .ok()?;
        if buf.is_null() {
            return None;
        }
        let info = buf.0.cast::<WTSINFOEXW>();
        let locked = (len as usize >= size_of::<WTSINFOEXW>() && (*info).Level == 1).then(|| {
            let flags = (*info).Data.WTSInfoExLevel1.SessionFlags;
            u32::try_from(flags) == Ok(WTS_SESSIONSTATE_LOCK)
        });
        WTSFreeMemory(buf.0.cast());
        locked
    }
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: a stale window handle only yields zero.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
    pid
}

fn hosted_pid(frame: HWND, host: u32) -> Option<u32> {
    struct Search {
        host: u32,
        found: Option<u32>,
    }
    unsafe extern "system" fn visit(child: HWND, param: LPARAM) -> BOOL {
        // SAFETY: `param` points to the `Search` below, alive during the call.
        let s = unsafe { &mut *(param.0 as *mut Search) };
        let pid = pid_of(child);
        if pid != 0 && pid != s.host {
            s.found = Some(pid);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut s = Search { host, found: None };
    // SAFETY: the callback only runs during this call.
    unsafe {
        let _ = EnumChildWindows(Some(frame), Some(visit), LPARAM(&raw mut s as isize));
    }
    s.found
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: for other processes this reads a copy kept by Windows, so it cannot
    // hang on a frozen program.
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..usize::try_from(n).unwrap_or(0).min(buf.len())])
}

fn image_path(pid: u32) -> Option<String> {
    // SAFETY: the handle is closed on every path after it was opened.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &raw mut len,
        );
        let _ = CloseHandle(h);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// The program's own name for itself, such as "Visual Studio Code".
fn description(path: &str) -> Option<String> {
    let file = HSTRING::from(path);
    // SAFETY: the buffer outlives every pointer taken into it, and lengths come
    // from Windows.
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |key: &str| -> Option<(*mut core::ffi::c_void, u32)> {
            let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
            let ok = VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(key), &raw mut p, &raw mut n);
            (ok.as_bool() && !p.is_null() && n > 0).then_some((p, n))
        };
        let (p, n) = query("\\VarFileInfo\\Translation")?;
        if n < 4 {
            return None;
        }
        let lang = *p.cast::<[u16; 2]>();
        let (p, n) = query(&format!(
            "\\StringFileInfo\\{:04x}{:04x}\\FileDescription",
            lang[0], lang[1]
        ))?;
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(p.cast::<u16>(), n as usize));
        let text = text.trim_end_matches('\0').trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

/// Reads browser windows on its own thread, because UI Automation can be slow and
/// the recorder must never wait. Only the host leaves this struct.
struct AddressReader {
    ask: SyncSender<Question>,
    answers: Receiver<(Question, Option<Page>)>,
    waiting: bool,
    known: Option<(Question, Option<Page>)>,
}

#[derive(Clone, PartialEq, Eq)]
struct Question {
    hwnd: isize,
    title: String,
    host: bool,
}

#[derive(Clone, Default)]
struct Page {
    host: Option<String>,
    private: bool,
}

impl AddressReader {
    fn start() -> Self {
        let (ask, inbox) = sync_channel::<Question>(1);
        let (out, answers) = sync_channel(4);
        std::thread::spawn(move || {
            let Some(uia) = address::Automation::new() else {
                return;
            };
            while let Ok(q) = inbox.recv() {
                let page = uia.read(q.hwnd, q.host);
                if out.send((q, page)).is_err() {
                    break;
                }
            }
        });
        Self {
            ask,
            answers,
            waiting: false,
            known: None,
        }
    }

    /// What is known about this window, and asks when the page is new. `None`
    /// while it is not yet known whether the window is private.
    fn lookup(&mut self, hwnd: HWND, title: &str, host: bool) -> Option<Page> {
        while let Ok(a) = self.answers.try_recv() {
            self.waiting = false;
            self.known = Some(a);
        }
        let q = Question {
            hwnd: hwnd.0 as isize,
            title: title.to_string(),
            host,
        };
        if let Some((known, Some(page))) = &self.known
            && *known == q
        {
            return Some(page.clone());
        }
        // A window is private or not for as long as it lives. Only the page changed.
        let same_window = match &self.known {
            Some((k, Some(page))) if k.hwnd == q.hwnd => Some(Page {
                host: None,
                private: page.private,
            }),
            _ => None,
        };
        if !self.waiting && self.ask.try_send(q).is_ok() {
            self.waiting = true;
        }
        same_window
    }
}

mod address {
    use super::{HWND, PRIVATE_MARKS, Page, host_of};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
        IUIAutomationValuePattern, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
        UIA_ValuePatternId,
    };

    const MAX_ELEMENTS: usize = 400;

    pub struct Automation {
        uia: IUIAutomation,
        walker: IUIAutomationTreeWalker,
    }

    impl Automation {
        pub fn new() -> Option<Self> {
            // SAFETY: plain COM start-up on a thread of our own.
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
                let uia: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
                let walker = uia.ControlViewWalker().ok()?;
                Some(Self { uia, walker })
            }
        }

        /// Whether the window is private, and the host in its address bar if asked.
        /// `None` when the window did not answer.
        pub fn read(&self, hwnd: isize, host: bool) -> Option<Page> {
            // SAFETY: a closed window makes the call fail, which ends the lookup.
            unsafe {
                let root = self
                    .uia
                    .ElementFromHandle(HWND(hwnd as *mut core::ffi::c_void))
                    .ok()?;
                let name = root.CurrentName().ok()?.to_string().to_lowercase();
                let private = PRIVATE_MARKS.iter().any(|m| name.contains(m));
                let host = if host && !private { self.find_address(&root) } else { None };
                Some(Page { host, private })
            }
        }

        /// Walks the browser's own controls. Page contents live under a Document
        /// element, and those are never entered.
        unsafe fn find_address(&self, root: &IUIAutomationElement) -> Option<String> {
            let mut queue = std::collections::VecDeque::from([root.clone()]);
            let mut seen = 0;
            while let Some(el) = queue.pop_front() {
                seen += 1;
                if seen > MAX_ELEMENTS {
                    return None;
                }
                // SAFETY: plain property reads on a live COM object.
                let kind = unsafe { el.CurrentControlType() }.ok()?;
                if kind == UIA_DocumentControlTypeId {
                    continue;
                }
                if kind == UIA_EditControlTypeId {
                    // While someone types here it is not an address yet.
                    if unsafe { el.CurrentHasKeyboardFocus() }.is_ok_and(|b| b.as_bool()) {
                        return None;
                    }
                    let value = unsafe {
                        el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                            .and_then(|v| v.CurrentValue())
                    };
                    if let Ok(v) = value {
                        return host_of(&v.to_string());
                    }
                    continue;
                }
                let mut child = unsafe { self.walker.GetFirstChildElement(&el) }.ok();
                while let Some(c) = child {
                    child = unsafe { self.walker.GetNextSiblingElement(&c) }.ok();
                    queue.push_back(c);
                }
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // These read clocks and our own test process only, never another window.

    #[test]
    fn the_three_clocks_move_together_while_awake() {
        let a = stamp();
        std::thread::sleep(std::time::Duration::from_millis(120));
        let b = stamp();
        let (boot, awake, wall) = (b.boot - a.boot, b.awake - a.awake, b.wall - a.wall);
        assert!((100..2_000).contains(&boot), "{boot}");
        assert!((boot - awake).abs() < 40);
        assert!((boot - wall).abs() < 60);
        assert!(a.boot >= a.awake);
    }

    #[test]
    fn idle_and_lock_state_are_readable() {
        assert!(idle_ms() >= 0);
        assert!(session_locked().is_some());
    }

    #[test]
    fn our_own_process_has_a_path() {
        let p = image_path(std::process::id()).unwrap();
        assert!(p.to_lowercase().ends_with(".exe"));
        assert!(image_path(0).is_none());
    }

    /// Reads real windows, but only those of the processes named in
    /// `DAYTRACE_ONLY_PIDS`, and prints them. Run by hand.
    #[test]
    #[ignore = "needs windows opened for it"]
    fn reads_the_windows_opened_for_this_test() {
        unsafe extern "system" fn visit(w: HWND, param: LPARAM) -> BOOL {
            // SAFETY: `param` is the vector below, which outlives the call.
            let list = unsafe { &mut *(param.0 as *mut Vec<HWND>) };
            list.push(w);
            true.into()
        }
        let mut source = WindowsSource::new();
        let only = source.only.clone().expect("set DAYTRACE_ONLY_PIDS");
        let mut all: Vec<HWND> = Vec::new();
        // SAFETY: the callback only runs during this call.
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::EnumWindows(
                Some(visit),
                LPARAM(&raw mut all as isize),
            )
        }
        .unwrap();
        let uia = address::Automation::new().unwrap();
        for w in all.into_iter().filter(|w| only.contains(&pid_of(*w))) {
            let title = window_title(w);
            // SAFETY: a plain query about a window handle.
            let visible = unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(w) };
            if title.is_empty() || !visible.as_bool() {
                continue;
            }
            let p = source.program(pid_of(w)).unwrap();
            let began = std::time::Instant::now();
            let page = uia.read(w.0 as isize, true);
            let (host, private) = page.map_or((None, None), |p| (p.host, Some(p.private)));
            println!(
                "{} | {} | {title} | host {host:?} | private {private:?} | {} ms",
                p.exe,
                p.name,
                began.elapsed().as_millis()
            );
        }
    }
}
