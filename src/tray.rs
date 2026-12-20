//! Notification icon. The invisible receiver handles Explorer restarts and shutdown.
use super::{wide, State, RETRY, WINDOW_CLASS, WINDOW_TITLE};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
type H = isize;
const TRAY: u32 = 0x8001;
const TICK: usize = 2;
static RECREATED: AtomicU32 = AtomicU32::new(0);
static ICON: AtomicIsize = AtomicIsize::new(0);
static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
static STATUS: AtomicU32 = AtomicU32::new(0);
pub static REGISTERED: AtomicBool = AtomicBool::new(false);
#[repr(C)]
struct Notify {
    size: u32,
    hwnd: H,
    id: u32,
    flags: u32,
    message: u32,
    icon: H,
    tip: [u16; 128],
    state: u32,
    mask: u32,
    info: [u16; 256],
    timeout: u32,
    title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon: H,
}
#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}
#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(action: u32, data: *const Notify) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn LoadImageW(inst: H, name: *const u16, kind: u32, w: i32, h: i32, flags: u32) -> H;
    fn GetSystemMetrics(index: i32) -> i32;
    fn DestroyIcon(h: H) -> i32;
    fn CreatePopupMenu() -> H;
    fn AppendMenuW(menu: H, flags: u32, id: usize, label: *const u16) -> i32;
    fn DestroyMenu(menu: H) -> i32;
    fn TrackPopupMenu(
        menu: H,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        h: H,
        r: *const u8,
    ) -> i32;
    fn GetCursorPos(p: *mut Point) -> i32;
    fn SetForegroundWindow(h: H) -> i32;
    fn SetTimer(h: H, id: usize, ms: u32, cb: usize) -> usize;
    fn KillTimer(h: H, id: usize) -> i32;
    fn DestroyWindow(h: H) -> i32;
    fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32;
}
pub fn update(s: &State) {
    let code = if s.port && !super::DJAY.load(Relaxed) {
        6
    } else if !s.linked {
        if s.error.is_empty() {
            0
        } else {
            1
        }
    } else if !s.jog_profile {
        2
    } else if !s.roll_profile {
        3
    } else if super::STATS.retrying.load(Relaxed) {
        7
    } else if !s.osc_live {
        4
    } else {
        5
    };
    STATUS.store(code, Relaxed);
}
fn status() -> (u32, &'static str) {
    let code = STATUS.load(Relaxed);
    (
        code,
        match code {
            1 => "Нет связи · повторяю подключение",
            2 => "MX2 подключён · жду djay",
            3 => "MX2 подключён · проверь профиль",
            4 => "MX2 подключён · UMP · жду OSC",
            5 => "MX2 подключён · UMP + OSC",
            6 => "Жду djay Pro · MX2 свободен",
            7 => "MX2 подключён · нет связи с подсветкой",
            _ => "Подключение…",
        },
    )
}
fn icon(code: u32) -> H {
    // IDs match the icon groups in build.rs. Load an owned handle for refresh().
    let group: usize = match code {
        5 => 1,
        1 | 3 | 7 => 3,
        _ => 2,
    };
    unsafe {
        let size = GetSystemMetrics(49).clamp(16, 64); // SM_CXSMICON
        LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            group as *const u16,
            1,
            size,
            size,
            0,
        )
    }
}
#[test]
fn tray_icons_are_embedded_for_all_states() {
    for code in 0..=7 {
        let handle = icon(code);
        assert_ne!(handle, 0, "state {code}");
        assert_ne!(unsafe { DestroyIcon(handle) }, 0);
    }
}
fn data(h: H) -> Notify {
    let mut d: Notify = unsafe { std::mem::zeroed() };
    d.size = std::mem::size_of::<Notify>() as u32;
    d.hwnd = h;
    d.id = 1;
    d
}
fn refresh(h: H) {
    let (code, text) = status();
    if LAST.load(Relaxed) == code && REGISTERED.load(Relaxed) {
        return;
    }
    let mut d = data(h);
    d.flags = 1 | 2 | 4;
    d.message = TRAY;
    d.icon = icon(code);
    if d.icon == 0 {
        return;
    }
    for (slot, u) in d
        .tip
        .iter_mut()
        .take(127)
        .zip(format!("{WINDOW_TITLE}\n{text}").encode_utf16())
    {
        *slot = u;
    }
    unsafe {
        // A resolution change after sleep can broadcast TaskbarCreated
        // without deleting this HWND/id. NIM_ADD alone then fails forever.
        let added = Shell_NotifyIconW(1, &d) != 0 || Shell_NotifyIconW(0, &d) != 0;
        REGISTERED.store(added, Relaxed);
        if added {
            LAST.store(code, Relaxed);
            let old = ICON.swap(d.icon, Relaxed);
            if old != 0 {
                DestroyIcon(old);
            }
        } else {
            DestroyIcon(d.icon);
        }
    }
}
fn menu(h: H) {
    let (_, text) = status();
    unsafe {
        let m = CreatePopupMenu();
        if m == 0 {
            return;
        }
        AppendMenuW(
            m,
            1,
            0,
            wide(&format!("{WINDOW_TITLE}   ·   {text}")).as_ptr(),
        );
        AppendMenuW(m, 0x800, 0, std::ptr::null());
        AppendMenuW(m, 0, 1, wide("Переподключить MX2").as_ptr());
        AppendMenuW(m, 0x800, 0, std::ptr::null());
        AppendMenuW(m, 0, 3, wide("Выход").as_ptr());
        let mut point = Point::default();
        GetCursorPos(&mut point);
        SetForegroundWindow(h);
        let id = TrackPopupMenu(
            m,
            0x100 | 2 | 0x80,
            point.x,
            point.y,
            0,
            h,
            std::ptr::null(),
        );
        DestroyMenu(m);
        PostMessageW(h, 0, 0, 0);
        match id {
            1 => {
                super::RECONNECT.store(true, std::sync::atomic::Ordering::Release);
                RETRY.store(true, std::sync::atomic::Ordering::Release);
            }
            3 => {
                DestroyWindow(h);
            }
            _ => {}
        }
    }
}
// WM_POWERBROADCAST is delivered to the invisible top-level tray window.
// Avoid I/O on the shell thread. The worker releases held notes, drops the old
// HID and MIDI handles and reads new hardware baselines on resume.
fn power(event: usize) {
    use std::sync::atomic::Ordering::{AcqRel, Release};
    match event {
        4 => {
            if !super::ASLEEP.swap(true, AcqRel) {
                super::SUSPENDS.fetch_add(1, Relaxed);
            }
            RETRY.store(true, Release);
        }
        18 | 7 | 6 => {
            let was_asleep = super::ASLEEP.swap(false, AcqRel);
            // Automatic resume is usually followed by user resume. Reopen once.
            if was_asleep || event == 18 || event == 6 {
                super::RESUMES.fetch_add(1, Release);
                LAST.store(u32::MAX, Relaxed);
                RETRY.store(true, Release);
            }
        }
        _ => {}
    }
}
pub fn hook(h: H, m: u32, w: usize, l: isize) -> Option<isize> {
    if m != 0 && m == RECREATED.load(Relaxed) {
        REGISTERED.store(false, Relaxed);
        refresh(h);
        return Some(0);
    }
    match m {
        1 => unsafe {
            RECREATED.store(
                RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
                Relaxed,
            );
            refresh(h);
            SetTimer(h, TICK, 1000, 0);
        },
        0x218 => {
            power(w);
            return Some(1);
        }
        0x113 if w == TICK => {
            use std::sync::atomic::Ordering::{Acquire, Release};
            if super::RELAUNCH.load(Acquire)
                && !super::ASLEEP.load(Acquire)
                && !super::STOP.load(Acquire)
            {
                if super::launch_successor().is_ok() {
                    super::STOP.store(true, Release);
                    unsafe {
                        DestroyWindow(h);
                    }
                } else {
                    super::RELAUNCH.store(false, Release);
                }
            } else {
                refresh(h);
            }
        }
        TRAY => match l as u32 {
            0x205 | 0x7b | 0x202 | 0x400 | 0x401 => menu(h),
            _ => {}
        },
        0x11 => return Some(1),
        0x16 if w != 0 => unsafe {
            super::STOP.store(true, Relaxed);
            DestroyWindow(h);
        },
        2 => unsafe {
            KillTimer(h, TICK);
            Shell_NotifyIconW(2, &data(h));
            REGISTERED.store(false, Relaxed);
            let old = ICON.swap(0, Relaxed);
            if old != 0 {
                DestroyIcon(old);
            }
            PostQuitMessage(0);
        },
        _ => return None,
    }
    Some(0)
}
use std::{ffi::c_void, ptr::null};
type Handle = H;
#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: Handle,
    code: u32,
    w: usize,
    l: isize,
    time: u32,
    x: i32,
    y: i32,
    private: u32,
}
#[repr(C)]
struct Class {
    style: u32,
    proc: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
    extra: i32,
    wextra: i32,
    inst: Handle,
    icon: Handle,
    cursor: Handle,
    brush: Handle,
    menu: *const u16,
    name: *const u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}
#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const Class) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Handle,
        menu: Handle,
        inst: Handle,
        param: *const c_void,
    ) -> Handle;
    fn DefWindowProcW(hwnd: Handle, m: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, h: Handle, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;

    fn PostQuitMessage(code: i32);
    #[cfg(test)]
    fn IsWindowVisible(h: H) -> i32;
}
type Hook = fn(H, u32, usize, isize) -> Option<isize>;
std::thread_local!(static HANDLER: std::cell::Cell<Hook> = const {std::cell::Cell::new(hook)});
unsafe extern "system" fn receiver(h: H, m: u32, w: usize, l: isize) -> isize {
    let dispatch = HANDLER.with(|v| v.get());
    dispatch(h, m, w, l).unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}
pub fn run() {
    run_with(hook)
}
fn run_with(dispatch: Hook) {
    HANDLER.with(|v| v.set(dispatch));
    unsafe {
        let name = wide(if cfg!(test) {
            "MX2TrayTestReceiver"
        } else {
            WINDOW_CLASS
        });
        let inst = GetModuleHandleW(null());
        let class = Class {
            style: 0,
            proc: receiver,
            extra: 0,
            wextra: 0,
            inst,
            icon: 0,
            cursor: 0,
            brush: 0,
            menu: null(),
            name: name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        // A message-only HWND would miss the TaskbarCreated broadcast.
        let h = CreateWindowExW(
            0x80,
            name.as_ptr(),
            wide(WINDOW_TITLE).as_ptr(),
            0x80000000,
            0,
            0,
            0,
            0,
            0,
            0,
            inst,
            null(),
        );
        if h == 0 {
            return;
        }
        let mut msg = Msg::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an interactive desktop with Explorer"]
    fn shell_registers_and_removes_hidden_icon() {
        static SEEN: AtomicBool = AtomicBool::new(false);
        fn hook_test(h: H, m: u32, w: usize, l: isize) -> Option<isize> {
            let result = hook(h, m, w, l);
            if m == 0x113 && w == TICK {
                // Explorer may announce a new taskbar while the old icon still exists.
                let old = REGISTERED.load(Relaxed);
                hook(h, RECREATED.load(Relaxed), 0, 0);
                let retained = REGISTERED.load(Relaxed);
                unsafe {
                    Shell_NotifyIconW(2, &data(h));
                }
                hook(h, RECREATED.load(Relaxed), 0, 0);
                SEEN.store(
                    old && retained
                        && REGISTERED.load(Relaxed)
                        && unsafe { IsWindowVisible(h) == 0 },
                    Relaxed,
                );
                unsafe {
                    DestroyWindow(h);
                }
            }
            result
        }
        run_with(hook_test);
        assert!(SEEN.load(Relaxed));
        assert!(!REGISTERED.load(Relaxed));
        assert_eq!(ICON.load(Relaxed), 0);
    }
    #[test]
    fn sleep_invalidates_midi_once_even_if_worker_missed_suspend() {
        use super::super::{obsolete, ASLEEP, RESUMES, SUSPENDS};
        assert!(!obsolete(0));
        assert_eq!(hook(0, 0x218, 4, 0), Some(1));
        assert!(ASLEEP.load(Relaxed) && RETRY.swap(false, Relaxed));
        assert!(obsolete(0));
        power(10);
        assert!(ASLEEP.load(Relaxed) && !RETRY.load(Relaxed));
        power(18);
        assert!(!ASLEEP.load(Relaxed) && RETRY.swap(false, Relaxed));
        power(7);
        assert!(obsolete(0) && !obsolete(1));
        assert!(!RETRY.load(Relaxed));
        power(4);
        power(7);
        assert!(RETRY.swap(false, Relaxed) && !ASLEEP.load(Relaxed));
        assert_eq!(SUSPENDS.load(Relaxed), 2);
        assert_eq!(RESUMES.load(Relaxed), 2);
        assert!(obsolete(1) && !obsolete(2));
    }
    #[test]
    fn win64_notify_layout() {
        assert_eq!(std::mem::size_of::<super::Notify>(), 976)
    }
}
