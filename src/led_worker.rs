//! Only the LED thread opens, writes and closes the output collection.
//! One slot per bridge. A new HID link has a unique identity, even at the same path.
use mx2_check::{
    hid::Device,
    lights::{Image, DARK},
};
use std::{
    io,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
        Arc, Condvar, LazyLock, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

type Write = Box<dyn FnMut(&Image) -> io::Result<()>>;
type Open = dyn Fn() -> io::Result<Write> + Send + Sync;
const BACKOFF: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Stats {
    pub frames: AtomicU64,
    pub replaced: AtomicU64,
    pub errors: AtomicU64,
    pub retrying: AtomicBool,
    pub cleared: AtomicBool,
    pub intro: AtomicU32,
    pub intro_ms: AtomicU32,
    pub clip: [AtomicU64; 2],
}
pub static STATS: LazyLock<Arc<Stats>> = LazyLock::new(Default::default);

#[derive(Clone, Copy)]
struct Frame {
    image: Image,
    intro_ms: Option<u32>,
}
#[derive(Default)]
struct Slot {
    target: Option<Arc<Open>>,
    pending: Option<Frame>,
    quit: bool,
}
impl Slot {
    fn same(&self, target: &Arc<Open>) -> bool {
        self.target.as_ref().is_some_and(|t| Arc::ptr_eq(t, target))
    }
}
#[derive(Default)]
struct Mailbox {
    slot: Mutex<Slot>,
    wake: Condvar,
}
pub struct Output {
    mailbox: Arc<Mailbox>,
    stats: Arc<Stats>,
    worker: Option<thread::JoinHandle<()>>,
    last: Option<Image>,
}
impl Output {
    pub fn start(stats: Arc<Stats>) -> Self {
        let mailbox = Arc::new(Mailbox::default());
        let shared = mailbox.clone();
        let log = stats.clone();
        let worker = thread::Builder::new()
            .name("mx2-led".into())
            .spawn(move || run(&shared, &log))
            .ok();
        // Leave transport usable even if Windows refused a thread.
        if worker.is_none() {
            stats.errors.fetch_add(1, Relaxed);
            stats.retrying.store(true, Relaxed);
        }
        Self {
            mailbox,
            stats,
            worker,
            last: None,
        }
    }

    pub fn attach(&mut self, device: &Device) {
        let target = device.led_target();
        self.select(Some(Arc::new(move || {
            let mut writer = target.open()?;
            Ok(Box::new(move |frame: &Image| writer.send(frame)) as Write)
        })));
    }
    pub fn detach(&mut self) {
        self.select(None);
    }
    fn select(&mut self, target: Option<Arc<Open>>) {
        let mut slot = self.mailbox.slot.lock().unwrap();
        slot.target = target;
        slot.pending = None;
        self.last = None;
        drop(slot);
        self.mailbox.wake.notify_one();
    }
    // Never queue behind USB or wait for the worker. If the slot is busy, the
    // next HID cycle will try again because last only records accepted images.
    pub fn submit(&mut self, image: Image, intro_ms: Option<u32>) {
        if self.last == Some(image) {
            return;
        }
        let Ok(mut slot) = self.mailbox.slot.try_lock() else {
            return;
        };
        if slot.target.is_none() {
            return;
        }
        let old = slot.pending.replace(Frame { image, intro_ms });
        self.last = Some(image);
        drop(slot);
        if old.is_some() {
            self.stats.replaced.fetch_add(1, Relaxed);
        } else {
            self.mailbox.wake.notify_one();
        }
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        let Some(worker) = self.worker.take() else {
            return;
        };
        {
            let mut slot = self.mailbox.slot.lock().unwrap();
            slot.target = None;
            slot.pending = None;
            slot.quit = true;
        }
        self.mailbox.wake.notify_one();
        // Only on process exit. Allow the in-flight write and blackout to
        // finish, but don't hang shutdown if the USB driver ignores cancellation.
        let end = Instant::now() + Duration::from_millis(600);
        while !worker.is_finished() && Instant::now() < end {
            thread::sleep(Duration::from_millis(2));
        }
        if worker.is_finished() {
            let _ = worker.join();
        }
    }
}

fn run(mailbox: &Mailbox, stats: &Stats) {
    loop {
        let target = {
            let slot = mailbox.slot.lock().unwrap();
            let slot = mailbox
                .wake
                .wait_while(slot, |s| s.target.is_none() && !s.quit)
                .unwrap();
            if slot.quit {
                return;
            }
            slot.target.clone().unwrap()
        };
        stats.intro.store(0, Relaxed);
        stats.intro_ms.store(0, Relaxed);
        stats.cleared.store(false, Relaxed);
        stats.retrying.store(false, Relaxed);
        write_link(mailbox, stats, &target);
    }
}

fn write_link(mailbox: &Mailbox, stats: &Stats, target: &Arc<Open>) {
    let mut writer: Option<Write> = None;
    let mut clip = 0;
    let mut touched = false;
    loop {
        let mut slot = mailbox.slot.lock().unwrap();
        slot = mailbox
            .wake
            .wait_while(slot, |s| s.same(target) && s.pending.is_none())
            .unwrap();
        if !slot.same(target) {
            break;
        }
        // Opening can block too. Re-read the slot afterwards so an old frame
        // never wins over a newer frame or a detach during open.
        if writer.is_none() {
            drop(slot);
            writer = target().ok();
            if writer.is_some() {
                continue;
            }
        } else {
            let frame = slot.pending.take().unwrap();
            drop(slot);
            touched = true;
            if writer.as_mut().unwrap()(&frame.image).is_ok() {
                stats.retrying.store(false, Relaxed);
                stats.frames.fetch_add(1, Relaxed);
                if let Some(at) = frame.intro_ms {
                    if stats.intro.fetch_add(1, Relaxed) == 0 {
                        stats.intro_ms.store(at, Relaxed);
                    }
                }
                if clip != frame.image[86] {
                    clip = frame.image[86];
                    stats.clip[usize::from(clip == 0)].fetch_add(1, Relaxed);
                }
                continue;
            }
            writer = None;
            // Keep a static image eligible for retry even with no new input.
            let mut slot = mailbox.slot.lock().unwrap();
            if slot.same(target) {
                slot.pending.get_or_insert(frame);
            }
        }
        stats.errors.fetch_add(1, Relaxed);
        stats.retrying.store(true, Relaxed);
        let slot = mailbox.slot.lock().unwrap();
        // New frames replace one another during backoff. Only a disconnect
        // or shutdown interrupts the timer.
        drop(
            mailbox
                .wake
                .wait_timeout_while(slot, BACKOFF, |s| s.same(target))
                .unwrap(),
        );
    }
    // The slot guard has been dropped. Discard all pending colours before
    // blackout and close this writer before touching the next device.
    if touched {
        let ok = writer
            .or_else(|| target().ok())
            .is_some_and(|mut write| write(&DARK).is_ok());
        stats.cleared.store(ok, Relaxed);
        if !ok {
            stats.errors.fetch_add(1, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mx2_check::bridge::Bridge;
    use std::sync::mpsc::{channel, Receiver};
    const LIMIT: Duration = Duration::from_secs(3);

    fn setup() -> (Output, Arc<Stats>) {
        let stats = Arc::new(Stats::default());
        let output = Output::start(stats.clone());
        assert!(output.worker.is_some());
        (output, stats)
    }
    fn post(out: &mut Output, image: Image) {
        let start = Instant::now();
        while out.last != Some(image) {
            out.submit(image, None);
            assert!(start.elapsed() < LIMIT);
            thread::yield_now();
        }
    }
    fn sink() -> (Arc<Open>, Receiver<Image>) {
        let (tx, rx) = channel();
        let open: Arc<Open> = Arc::new(move || {
            let tx = tx.clone();
            Ok(Box::new(move |image: &Image| {
                let _ = tx.send(*image);
                Ok(())
            }) as Write)
        });
        (open, rx)
    }

    #[test]
    fn stalled_write_cannot_delay_jog_touch_rotation_or_release() {
        let (mut out, stats) = setup();
        let (tx, rx) = channel();
        let (go, wait) = channel();
        let wait = Arc::new(Mutex::new(wait));
        out.select(Some(Arc::new(move || {
            let (tx, wait) = (tx.clone(), wait.clone());
            Ok(Box::new(move |image: &Image| {
                let _ = tx.send(*image);
                if image[0] == 1 {
                    wait.lock().unwrap().recv_timeout(LIMIT).unwrap();
                }
                Ok(())
            }) as Write)
        })));
        post(&mut out, [1; 105]);
        assert_eq!(rx.recv_timeout(LIMIT).unwrap(), [1; 105]);
        // The mock driver will not return until the control work is complete.
        let mut b = Bridge::default();
        b.feedback([0x92, 123, 0]);
        let mut commands = Vec::new();
        let mut send = |m| {
            commands.push(m);
            Ok(())
        };
        b.input(0, &mut send).unwrap();
        b.rotation([0, 0], &mut send).unwrap();
        b.input(1 << 80, &mut send).unwrap();
        for i in 1..=10_000 {
            post(&mut out, [2 + (i % 100) as u8; 105]);
            b.rotation([i, 0], &mut send).unwrap();
        }
        b.input(0, &mut send).unwrap();
        assert_eq!(commands[0], [0x90, 33, 127]);
        assert_eq!(commands.len(), 10_002);
        assert!(commands[1..=10_000].iter().all(|m| *m == [0xb0, 19, 65]));
        assert_eq!(commands[10_001], [0x80, 33, 0]);
        assert_eq!(stats.replaced.load(Relaxed), 9999);
        assert_eq!(stats.frames.load(Relaxed), 0);
        go.send(()).unwrap();
        assert_eq!(rx.recv_timeout(LIMIT).unwrap(), [2; 105]);
        drop(out);
        assert_eq!(rx.recv_timeout(LIMIT).unwrap(), DARK);
        assert!(rx.try_recv().is_err());
        assert!(stats.cleared.load(Relaxed));
    }

    #[test]
    fn retries_static_image_after_open_and_write_errors() {
        let (mut out, stats) = setup();
        let (sink, rx) = sink();
        let attempts = AtomicU32::new(0);
        out.select(Some(Arc::new(move || {
            match attempts.fetch_add(1, Relaxed) {
                0 => Err(io::Error::other("open")),
                1 => Ok(Box::new(|_: &Image| Err(io::Error::other("write"))) as Write),
                _ => sink(),
            }
        })));
        post(&mut out, [42; 105]);
        assert_eq!(rx.recv_timeout(LIMIT).unwrap(), [42; 105]);
        drop(out);
        assert_eq!(stats.errors.load(Relaxed), 2);
        assert!(!stats.retrying.load(Relaxed));
        assert_eq!(stats.frames.load(Relaxed), 1);
        assert_eq!(rx.recv_timeout(LIMIT).unwrap(), DARK);
    }

    #[test]
    fn detach_discards_pending_colours_and_reopens_same_device() {
        let (mut out, stats) = setup();
        let (target, rx) = sink();
        for _ in 0..50 {
            // Each attach gets its own identity, even with an unchanged HID path.
            let factory = target.clone();
            out.select(Some(Arc::new(move || factory())));
            post(&mut out, [6; 105]);
            assert_eq!(rx.recv_timeout(LIMIT).unwrap(), [6; 105]);
            out.detach();
            assert_eq!(rx.recv_timeout(LIMIT).unwrap(), DARK);
        }
        drop(out);
        assert_eq!(stats.frames.load(Relaxed), 50);
        assert_eq!(stats.errors.load(Relaxed), 0);
    }

    #[test]
    fn device_switch_during_blocked_open_forgets_old_frames() {
        let (mut out, _) = setup();
        let (target, rx) = sink();
        let (opened, entered) = channel();
        let (go, wait) = channel();
        let wait = Mutex::new(wait);
        let old = target.clone();
        out.select(Some(Arc::new(move || {
            opened.send(()).unwrap();
            wait.lock().unwrap().recv_timeout(LIMIT).unwrap();
            old()
        })));
        post(&mut out, [5; 105]);
        entered.recv_timeout(LIMIT).unwrap();
        post(&mut out, [7; 105]);
        out.detach();
        out.select(Some(target));
        post(&mut out, [9; 105]);
        go.send(()).unwrap();
        assert_eq!(rx.recv_timeout(LIMIT).unwrap(), [9; 105]);
        drop(out);
        assert_eq!(rx.recv_timeout(LIMIT).unwrap(), DARK);
    }
}
