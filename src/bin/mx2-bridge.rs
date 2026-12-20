#![windows_subsystem = "windows"]
#[path = "../led_worker.rs"]
mod led_worker;
use led_worker::{Output, STATS};
#[path = "../tray.rs"]
mod tray;
use mx2_check::{
    aurora::Renderer,
    bridge::{msg, Bridge as State},
    decode::{parse, Report},
    hid::Device,
    loopback::Ump,
    meter::Meter,
    startup::{duration_ms, Startup, DEFAULT_MS},
};
use std::{
    io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        LazyLock, Mutex,
    },
    thread,
    time::Instant,
};
const WINDOW_CLASS: &str = "MX2RustBridge3";
const WINDOW_TITLE: &str = concat!("MX2 Bridge ", env!("CARGO_PKG_VERSION"));
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
static DJAY: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static RETRY: AtomicBool = AtomicBool::new(false);
static RELAUNCH: AtomicBool = AtomicBool::new(false);
static RECONNECT: AtomicBool = AtomicBool::new(false);
static ASLEEP: AtomicBool = AtomicBool::new(false);
static SUSPENDS: AtomicU32 = AtomicU32::new(0);
static RESUMES: AtomicU32 = AtomicU32::new(0);
static PORT_OPENS: AtomicU32 = AtomicU32::new(0);
static HID_LINKS: AtomicU32 = AtomicU32::new(0);
static TEST_CLIP: AtomicBool = AtomicBool::new(false);
static LOGGING: AtomicBool = AtomicBool::new(false);
fn publish(s: &State) {
    tray::update(s);
    if LOGGING.load(Ordering::Relaxed) {
        let mut snapshot = s.clone();
        snapshot.peak.writes = std::array::from_fn(|i| STATS.clip[i].load(Ordering::Relaxed));
        *STATE.lock().unwrap() = snapshot;
    }
}
fn report(s: &State) -> String {
    format!(
        "{}transport=UMP tray={} djay={} intro_writes={} intro_wait_ms={} cleared={}\nled_thread frames={} replaced={} errors={} retrying={}\nrecovery port_opens={} hid_links={} suspends={} resumes={} asleep={} pid={}\n",
        s.report(),
        tray::REGISTERED.load(Ordering::Relaxed),
        DJAY.load(Ordering::Relaxed),
        STATS.intro.load(Ordering::Relaxed),
        STATS.intro_ms.load(Ordering::Relaxed),
        STATS.cleared.load(Ordering::Relaxed),
        STATS.frames.load(Ordering::Relaxed),
        STATS.replaced.load(Ordering::Relaxed),
        STATS.errors.load(Ordering::Relaxed),
        STATS.retrying.load(Ordering::Relaxed),
        PORT_OPENS.load(Ordering::Relaxed), HID_LINKS.load(Ordering::Relaxed), SUSPENDS.load(Ordering::Relaxed), RESUMES.load(Ordering::Relaxed), ASLEEP.load(Ordering::Acquire),std::process::id()
    )
}
// No disk I/O in the real-time path. Coalesce samples for the optional log.
fn log_loop(path: PathBuf, temporary: bool) {
    let mut last = None;
    let start = Instant::now();
    loop {
        let s = STATE.lock().unwrap().clone();
        let text = report(&s);
        if last.as_ref() != Some(&text) {
            let _ = std::fs::write(&path, &text);
            last = Some(text);
        }
        if STOP.load(Ordering::Relaxed) || (temporary && start.elapsed().as_secs() >= 1200) {
            break;
        }
        thread::park_timeout(std::time::Duration::from_millis(150));
    }
    LOGGING.store(false, Ordering::Relaxed);
}
fn pump(s: &mut State, midi: &mut Ump) -> io::Result<()> {
    if midi.overflow() {
        return Err(io::Error::other("Переполнение очереди MIDI"));
    }
    for _ in 0..96 {
        if let Some(m) = midi.poll() {
            let before = s.jog_profile;
            let mix_before = s.mix_profile;
            let pro_before = s.pro_profile;
            let flux_before = s.flux_profile;
            let loop_before = s.loop_profile;
            s.feedback(m);
            if loop_before && !s.loop_profile {
                s.release_loops(|m| midi.send(m))?;
            }
            if flux_before && !s.flux_profile {
                s.release_flux(|m| midi.send(m))?;
            }
            if pro_before && !s.pro_profile {
                s.release_sync(|m| midi.send(m))?;
            }
            if (mix_before && !s.mix_profile) || pro_before != s.pro_profile {
                s.release_pads(|m| midi.send(m))?;
            }
            if before != s.jog_profile {
                s.release_jogs(|m| midi.send(m))?;
            }
        } else {
            break;
        }
    }

    Ok(())
}
// Track the lifetime of the main window, including while it is minimised.
// No focus changes, UI interaction, or per-packet process enumeration.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Host {
    window: isize,
    pid: u32,
}
impl Host {
    fn find() -> Option<Self> {
        unsafe {
            let window = FindWindowW(std::ptr::null(), wide("djay Pro").as_ptr());
            if window == 0 {
                return None;
            }
            let mut pid = 0;
            if GetWindowThreadProcessId(window, &mut pid) == 0 {
                return None;
            }
            let handle = OpenProcess(0x1000, 0, pid);
            if handle == 0 {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(handle);
            if ok == 0 {
                return None;
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            path.rsplit('\\')
                .next()?
                .eq_ignore_ascii_case("djayApp.exe")
                .then_some(Self { window, pid })
        }
    }
    fn alive(self) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(self.window, &mut pid) != 0 && self.pid == pid }
    }
}
fn connected(
    host: Host,
    s: &mut State,
    midi: &mut Ump,
    meter: &mut Meter,
    leds: &mut Output,
) -> io::Result<()> {
    let mut device = Device::open()?;
    leds.attach(&device);
    s.reset_input();
    s.error.clear();
    let mut renderer = Renderer::default();
    let start = Instant::now();
    // Optional tuning is read once per connection, outside the input loop.
    let intro_ms = std::env::current_exe()
        .ok()
        .and_then(|path| std::fs::read_to_string(path.with_file_name("startup-ms.txt")).ok())
        .map_or(DEFAULT_MS, |v| duration_ms(&v));
    let mut intro = Startup::default();
    let result = (|| -> io::Result<()> {
        if let Some(Report::Buttons { bits, encoders }) = parse(&device.seed(1)?) {
            s.controls(bits, encoders, |m| midi.send(m))?
        } else {
            return Err(io::Error::other("Не удалось прочитать кнопки MX2."));
        }
        if let Some(Report::Analog(v)) = parse(&device.seed(2)?) {
            s.analog(&v, |m| midi.send(m))?;
        } else {
            return Err(io::Error::other(
                "Не удалось прочитать положения фейдеров MX2.",
            ));
        }
        let mut clock = Instant::now();
        let mut last_jog = clock;
        let mut frames = 0u32;
        let mut status_tick = Instant::now();
        let mut host_tick = Instant::now();
        let mut input = false;
        while !STOP.load(Ordering::Relaxed) && !RETRY.load(Ordering::Relaxed) {
            if host_tick.elapsed().as_millis() >= 50 {
                if !host.alive() {
                    break;
                }
                host_tick = Instant::now();
            }
            let tx = s.tx;
            let report = device.read(45)?;
            // A read may complete on the far side of suspend. Never replay it.
            if ASLEEP.load(Ordering::Acquire) || RETRY.load(Ordering::Acquire) {
                break;
            }
            if let Some(b) = report {
                match parse(&b) {
                    Some(Report::Jogs(pos)) => {
                        frames += 1;
                        last_jog = Instant::now();
                        if !s.linked {
                            HID_LINKS.fetch_add(1, Ordering::Relaxed);
                            s.linked = true;
                        }
                        s.rotation(pos, |m| midi.send(m))?;
                    }
                    Some(Report::Buttons { bits, encoders }) => {
                        s.controls(bits, encoders, |m| midi.send(m))?
                    }
                    Some(Report::Analog(v)) => s.analog(&v, |m| midi.send(m))?,
                    _ => {}
                }
            }
            input |= tx != s.tx;
            if last_jog.elapsed().as_millis() > 2000 {
                return Err(io::Error::other("Нет потока HID. Проверь режим Native."));
            }
            pump(s, midi)?;
            meter.tick(s);
            renderer.tick(s, start.elapsed().as_millis() as u64, meter.beats());
            s.master_tick(
                Instant::now(),
                s.linked && TEST_CLIP.swap(false, Ordering::Relaxed),
            );
            let dt = clock.elapsed().as_secs_f32();
            if dt >= 1.0 {
                s.hz = (frames as f32 / dt).round() as u32;
                frames = 0;
                clock = Instant::now();
            }
            if s.linked {
                let image =
                    intro.timed_frame(s, start.elapsed().as_millis() as u64, input, intro_ms);
                leds.submit(
                    image,
                    match intro {
                        Startup::Playing(at) => Some(at as u32),
                        _ => None,
                    },
                );
            }
            if status_tick.elapsed().as_millis() >= 150 {
                publish(s);
                status_tick = Instant::now();
            }
        }
        Ok(())
    })();
    leds.detach();
    let _ = s.release_loops(|m| midi.send(m));
    let _ = s.release_flux(|m| midi.send(m));
    let _ = s.release_pads(|m| midi.send(m));
    s.reset_master();
    let _ = s.release_sync(|m| midi.send(m));
    if s.jog_profile {
        let _ = s.release_jogs(|m| midi.send(m));
    }
    for i in 0..4 {
        if s.down[i] {
            let _ = midi.send(msg(i, false));
            s.down[i] = false;
        }
    }
    s.reset_input();
    result
}
// A Windows resume can leave djay subscribed twice to a persistent MIDI
// port. Invalidate the entire connection even if the worker missed suspend.
fn obsolete(epoch: u32) -> bool {
    ASLEEP.load(Ordering::Acquire) || RESUMES.load(Ordering::Acquire) != epoch
}
fn interrupted(epoch: u32) -> bool {
    STOP.load(Ordering::Relaxed) || obsolete(epoch) || RECONNECT.load(Ordering::Acquire)
}
fn pause(epoch: u32, millis: u64) {
    for _ in 0..millis / 50 {
        if interrupted(epoch) {
            break;
        }
        thread::park_timeout(std::time::Duration::from_millis(50));
    }
}
#[derive(Default)]
struct Recovery {
    attempts: u8,
}
impl Recovery {
    fn arm(&mut self) {
        self.attempts = 2;
    }
    fn retry_silent(&mut self, received: u64) -> bool {
        if received != 0 {
            self.attempts = 0;
        }
        if self.attempts == 0 {
            return false;
        }
        self.attempts -= 1;
        true
    }
}
#[test]
fn silent_midi_retries_are_bounded_and_cancelled_by_feedback() {
    let mut r = Recovery::default();
    assert!(!r.retry_silent(0));
    r.arm();
    assert!(r.retry_silent(0));
    assert!(r.retry_silent(0));
    assert!(!r.retry_silent(0));
    r.arm();
    assert!(!r.retry_silent(1));
    assert!(!r.retry_silent(0));
}
fn session(
    s: &mut State,
    epoch: u32,
    osc: &mut Option<(Host, Meter)>,
    midi: &mut Ump,
    recovery: &mut Recovery,
    leds: &mut Output,
) -> io::Result<()> {
    PORT_OPENS.fetch_add(1, Ordering::Relaxed);
    s.port = true;
    DJAY.store(false, Ordering::Relaxed);
    publish(s);
    while !interrupted(epoch) {
        let Some(host) = Host::find() else {
            *osc = None;
            // Keep the named MIDI endpoint ready for djay. Leave HID and OSC free.
            thread::park_timeout(std::time::Duration::from_millis(300));
            continue;
        };
        DJAY.store(true, Ordering::Relaxed);
        publish(s);
        if osc.as_ref().map(|(owner, _)| *owner) != Some(host) {
            *osc = Some((host, Meter::default()));
        }
        let meter = &mut osc.as_mut().unwrap().1;
        if recovery.attempts > 0 {
            // An enumerated MIDI endpoint can be silent after Windows sleep.
            // Wait for actual djay feedback before claiming the hardware.
            let start = Instant::now();
            while s.rx == 0
                && start.elapsed().as_millis() < 4000
                && host.alive()
                && !interrupted(epoch)
            {
                pump(s, midi)?;
                meter.tick(s);
                thread::park_timeout(std::time::Duration::from_millis(10));
            }
            if interrupted(epoch) {
                break;
            }
            if !host.alive() {
                *osc = None;
                DJAY.store(false, Ordering::Relaxed);
                continue;
            }
            if recovery.retry_silent(s.rx) {
                return Err(io::Error::other(
                    "Нет ответа MIDI после пробуждения. Переподключаю порт.",
                ));
            }
        }
        let result = run_host(host, s, midi, meter, epoch, leds);
        DJAY.store(false, Ordering::Relaxed);
        if interrupted(epoch) {
            break;
        }
        result?;
        *osc = None;
        // Never restore the old deck, pad and playback state into a new session.
        *s = State::default();
        s.port = true;
        publish(s);
    }
    Ok(())
}
fn run_host(
    host: Host,
    s: &mut State,
    midi: &mut Ump,
    meter: &mut Meter,
    epoch: u32,
    leds: &mut Output,
) -> io::Result<()> {
    while !STOP.load(Ordering::Relaxed) && host.alive() {
        RETRY.swap(false, Ordering::AcqRel);
        if interrupted(epoch) {
            break;
        }
        match connected(host, s, midi, meter, leds) {
            Ok(()) => s.error.clear(),
            Err(e) => {
                s.error = if e.kind() == io::ErrorKind::NotFound {
                    "Жду MX2. Подключи контроллер в режиме Native.".into()
                } else {
                    e.to_string()
                };
                if midi.failed() || midi.overflow() {
                    return Err(e);
                }
            }
        }
        if STOP.load(Ordering::Relaxed) {
            break;
        }
        s.linked = false;
        publish(s);
        // Keep UMP and OSC connected through USB loss. Do not lose djay's
        // initial feedback, the selected mapping, or the track duration.
        for _ in 0..12 {
            if STOP.load(Ordering::Relaxed)
                || RETRY.load(Ordering::Acquire)
                || obsolete(epoch)
                || !host.alive()
            {
                break;
            }
            pump(s, midi)?;
            meter.tick(s);
            s.master_tick(Instant::now(), false);
            thread::park_timeout(std::time::Duration::from_millis(40));
        }
    }
    Ok(())
}
// Windows MIDI Services may keep a stale return path across sleep even
// after repeated pair creation in the same process. Start a fresh client only
// after the old worker has released its own pair. Never restart djay.
fn restart_args(args: impl Iterator<Item = std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    let mut args = args.peekable();
    if args.peek().is_some_and(|s| s == "--resumed") {
        args.next();
    }
    let mut out = vec![std::ffi::OsString::from("--resumed")];
    match args.next() {
        Some(mode)
            if mode == "--report"
                || mode == "--check-startup" && LOGGING.load(Ordering::Relaxed) =>
        {
            if let Some(path) = args.next() {
                out.extend([mode, path]);
            }
        }
        _ => out.push("--background".into()),
    }
    out
}
#[test]
fn repeated_resume_does_not_repeat_one_shot_commands_or_grow_args() {
    let args =
        ["--resumed", "--report", "folder name/log", "--test-clip"].map(std::ffi::OsString::from);
    assert_eq!(restart_args(args.clone().into_iter()), args[..3]);
    assert_eq!(
        restart_args(["--test-clip".into()].into_iter()),
        ["--resumed", "--background"]
    );
}
fn launch_successor() -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(std::env::current_exe()?)
        .args(restart_args(std::env::args_os().skip(1)))
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .spawn()?;
    Ok(())
}
fn worker(resumed: bool) {
    let mut leds = Output::start(STATS.clone());
    let mut epoch = 0;
    let mut osc = None;
    let mut recovery = Recovery::default();
    if resumed {
        recovery.arm();
    }
    while !STOP.load(Ordering::Relaxed) {
        if ASLEEP.load(Ordering::Acquire) {
            thread::park_timeout(std::time::Duration::from_millis(50));
            continue;
        }
        let now = RESUMES.load(Ordering::Acquire);
        if RECONNECT.swap(false, Ordering::AcqRel) || now != epoch {
            epoch = now;
            if STOP.load(Ordering::Acquire) {
                break;
            }
            RELAUNCH.store(true, Ordering::Release);
            while RELAUNCH.load(Ordering::Acquire) && !STOP.load(Ordering::Acquire) {
                thread::park_timeout(std::time::Duration::from_millis(50));
            }
            if STOP.load(Ordering::Acquire) {
                break;
            }
            // Process launch failed. Stay in the tray and retry locally.
            if osc.is_some() {
                recovery.arm();
            }
            RETRY.store(false, Ordering::Release);
            // Give djay time to observe the port removal before opening it again.
            pause(epoch, 2500);
            continue;
        }
        let mut s = State::default();
        let result = Ump::open(false).and_then(|mut midi| {
            let result = session(&mut s, epoch, &mut osc, &mut midi, &mut recovery, &mut leds);
            if obsolete(epoch) {
                // Don't remove the pair while WinMM and djay are suspended.
                // Keep it idle until both can see the removal notification.
                publish(&State::default());
                while ASLEEP.load(Ordering::Acquire) && !STOP.load(Ordering::Relaxed) {
                    thread::park_timeout(std::time::Duration::from_millis(50));
                }
                pause(RESUMES.load(Ordering::Acquire), 1500);
            }
            result
        });
        DJAY.store(false, Ordering::Relaxed);
        if interrupted(epoch) {
            publish(&State::default());
            continue;
        }
        if let Err(e) = result {
            s.error = e.to_string();
            s.linked = false;
            s.port = false;
            publish(&s);
            pause(epoch, 2500);
        }
    }
}
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(sa: *const u8, owner: i32, name: *const u16) -> *mut std::ffi::c_void;
    fn GetLastError() -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn QueryFullProcessImageNameW(h: isize, flags: u32, path: *mut u16, len: *mut u32) -> i32;
    fn CloseHandle(h: isize) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn GetWindowThreadProcessId(window: isize, pid: *mut u32) -> u32;
    fn FindWindowW(class: *const u16, title: *const u16) -> isize;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let mut mode = args.next().unwrap_or_default();
    let resumed = mode == "--resumed";
    if resumed {
        mode = args.next().unwrap_or_default();
        // Wait until the previous process has exited and WinMM has observed
        // removal of the port, then use the same single-instance check.
        thread::sleep(std::time::Duration::from_millis(4200));
    }
    unsafe {
        // Process lifetime mutex closes the launch race before the hidden HWND exists.
        let guard = CreateMutexW(std::ptr::null(), 0, wide(r"Local\MX2RustBridge2").as_ptr());
        let already = GetLastError() == 183;
        if guard.is_null() {
            return;
        }
        let hwnd = FindWindowW(wide(WINDOW_CLASS).as_ptr(), std::ptr::null());
        if already || hwnd != 0 {
            return;
        }
        if FindWindowW(wide("MX2LedCheck2").as_ptr(), std::ptr::null()) != 0 {
            return;
        }
    }
    let temporary = mode == "--check-startup";
    let log = if mode == "--report" || temporary {
        args.next().map(PathBuf::from)
    } else {
        None
    };
    if mode == "--test-clip" || args.any(|v| v == "--test-clip") {
        TEST_CLIP.store(true, Ordering::Relaxed);
    }
    let logger = log.as_ref().map(|p| {
        LOGGING.store(true, Ordering::Relaxed);
        let path = p.clone();
        thread::spawn(move || log_loop(path, temporary))
    });
    let t = thread::spawn(move || worker(resumed));
    tray::run();
    STOP.store(true, Ordering::Relaxed);
    t.thread().unpark();
    let _ = t.join();
    if let Some(l) = logger {
        l.thread().unpark();
        let _ = l.join();
    }
    if let Some(p) = log.filter(|_| !temporary) {
        let _ = std::fs::write(p, report(&STATE.lock().unwrap()));
    }
}
