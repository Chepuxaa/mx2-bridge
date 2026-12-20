//! Receive-only djay OSC. The light clock and VU meters share one loopback socket.
use crate::bridge::Bridge;
use std::{
    io,
    net::{Ipv4Addr, UdpSocket},
    time::Instant,
};

const DB: [f32; 9] = [-48., -30., -21., -15., -12., -9., -6., -3., 0.];
#[cfg(test)]
const PATHS: [&[u8]; 2] = [
    b"/djay/mixer/turntable1/meter",
    b"/djay/mixer/turntable2/meter",
];

#[derive(Default, Clone, Copy)]
pub struct Beat {
    pub phase: Option<f32>,
    pub number: Option<u8>,
    pub bpm: Option<f32>,
    pub left: Option<f32>,
}

#[derive(Default)]
struct Clock {
    phase: Option<(u64, f32)>,
    beat: Option<u8>,
    bpm: Option<f32>,
    position: Option<(u64, f32)>,
    duration: Option<f32>,
    last_rx: Option<u64>,
}
impl Clock {
    fn update(&mut self, ms: u64, field: &[u8], v: f32) {
        if self.last_rx.is_some_and(|t| ms.saturating_sub(t) > 2000) {
            *self = Self::default();
        }
        match field {
            b"playback/phase" if (0.0..=1.0).contains(&v) => self.phase = Some((ms, v)),
            b"playback/barPhase" if (0.0..4.0).contains(&v) => {
                self.phase = Some((ms, v.fract()));
                self.beat = Some(1 + v as u8);
            }
            b"playback/beat" if (1.0..=4.0).contains(&v) => self.beat = Some(v as u8),
            b"playback/bpm" if (20.0..=400.0).contains(&v) => self.bpm = Some(v),
            b"playback/time" if (-3600.0..=86400.0).contains(&v) => self.position = Some((ms, v)),
            b"song/duration" if (0.0..=86400.0).contains(&v) => self.duration = Some(v),
            b"song/loaded" if v == 0.0 => *self = Self::default(),
            _ => return,
        }
        self.last_rx = Some(ms);
    }
    fn sample(&self, ms: u64) -> Beat {
        let fresh = |&(t, _): &(u64, f32)| ms.saturating_sub(t) < 220;
        let phase = self.phase.filter(fresh).map(|(_, v)| v);
        let left = self
            .position
            .filter(fresh)
            .and_then(|(_, v)| self.duration.map(|dur| dur - v))
            .filter(|&v| v > 0.0);
        Beat {
            phase,
            number: phase.and(self.beat),
            bpm: phase.and(self.bpm),
            left,
        }
    }
}
fn parse_at(buf: &[u8], depth: u8, out: &mut [Option<f32>; 2], clocks: &mut [Clock; 2], ms: u64) {
    if buf.starts_with(b"#bundle\0") {
        if depth >= 4 || buf.len() < 16 {
            return;
        }
        let mut data = &buf[16..];
        while data.len() >= 4 {
            let n = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
            data = &data[4..];
            if n == 0 || n % 4 != 0 || n > data.len() {
                break;
            }
            parse_at(&data[..n], depth + 1, out, clocks, ms);
            data = &data[n..];
        }
        return;
    }
    let Some(end) = buf.iter().position(|&b| b == 0) else {
        return;
    };
    let path = &buf[..end];
    let (d, field) = if let Some(field) = path.strip_prefix(b"/djay/turntable1/") {
        (0, field)
    } else if let Some(field) = path.strip_prefix(b"/djay/turntable2/") {
        (1, field)
    } else if path == b"/djay/mixer/turntable1/meter" {
        (0, &b"meter"[..])
    } else if path == b"/djay/mixer/turntable2/meter" {
        (1, &b"meter"[..])
    } else {
        return;
    };
    let arg = (end + 4) & !3;
    let Some(tag) = buf.get(arg..arg + 4) else {
        return;
    };
    let bytes = &buf[arg + 4..];
    let v = match (tag, bytes.len()) {
        (b",f\0\0", 4) => f32::from_be_bytes(bytes.try_into().unwrap()),
        (b",i\0\0", 4) if field != b"meter" => i32::from_be_bytes(bytes.try_into().unwrap()) as f32,
        (b",d\0\0", 8) => f64::from_be_bytes(bytes.try_into().unwrap()) as f32,
        (b",F\0\0", 0) if field == b"song/loaded" => 0.,
        _ => return,
    };
    if !v.is_finite() {
        return;
    }
    if field == b"meter" {
        if (-400.0..=60.0).contains(&v) {
            out[d] = Some(v);
        }
    } else {
        clocks[d].update(ms, field, v);
    }
}
#[derive(Default)]
struct Channel {
    last: Option<u64>,
    db: f32,
    segments: u8,
    fall_at: u64,
}
impl Channel {
    fn update(&mut self, ms: u64, next: Option<f32>) -> bool {
        if let Some(v) = next {
            self.db = v;
            self.last = Some(ms);
        }
        let live = self.last.is_some_and(|t| ms.saturating_sub(t) < 450);
        if !live {
            self.segments = 0;
            return false;
        }
        let desired = DB.iter().filter(|&&threshold| self.db >= threshold).count() as u8;
        if desired >= self.segments {
            self.segments = desired;
            self.fall_at = ms + 42;
        } else if ms >= self.fall_at {
            self.segments -= 1;
            self.fall_at = ms + 29;
        }
        true
    }
}
pub struct Meter {
    start: Instant,
    socket: Option<UdpSocket>,
    retry: u64,
    poll_at: u64,
    channels: [Channel; 2],
    clocks: [Clock; 2],
    buf: [u8; 8192],
}
impl Default for Meter {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            socket: None,
            retry: 0,
            poll_at: 0,
            channels: Default::default(),
            clocks: Default::default(),
            buf: [0; 8192],
        }
    }
}
impl Meter {
    pub fn beats(&self) -> [Beat; 2] {
        let now = self.start.elapsed().as_millis() as u64;
        std::array::from_fn(|i| self.clocks[i].sample(now))
    }
    fn open() -> io::Result<UdpSocket> {
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 10000))?;
        s.set_nonblocking(true)?;
        Ok(s)
    }
    pub fn tick(&mut self, b: &mut Bridge) {
        let now = self.start.elapsed().as_millis() as u64;
        if now < self.poll_at {
            return;
        }
        self.poll_at = now + 5;
        if self.socket.is_none() && now >= self.retry {
            match Self::open() {
                Ok(s) => {
                    self.socket = Some(s);
                    b.osc_error.clear();
                }
                Err(e) => {
                    self.retry = now + 2000;
                    b.osc_error = if e.kind() == io::ErrorKind::AddrInUse {
                        "Порт 127.0.0.1:10000 занят. Повторяю подключение.".into()
                    } else {
                        "Не удалось открыть OSC на 127.0.0.1:10000. Повторяю подключение.".into()
                    };
                }
            }
        }
        let mut levels = [None; 2];
        if let Some(sock) = self.socket.as_ref() {
            for _ in 0..12 {
                match sock.recv_from(&mut self.buf) {
                    Ok((n, peer)) if peer.ip().is_loopback() => {
                        let mut pair = [None; 2];
                        parse_at(&self.buf[..n], 0, &mut pair, &mut self.clocks, now);
                        for d in 0..2 {
                            if let Some(val) = pair[d] {
                                levels[d] = Some(val);
                                b.osc_rx[d] += 1;
                            }
                        }
                    }
                    Ok(_) => continue,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) if e.raw_os_error() == Some(10040) => continue,
                    Err(_) => {
                        self.socket = None;
                        self.retry = now + 1500;
                        b.osc_error = "Прервался приём OSC. Повторяю подключение.".into();
                        break;
                    }
                }
            }
        }
        b.osc_live = false;
        for (d, ch) in self.channels.iter_mut().enumerate() {
            let live = ch.update(now, levels[d]);
            b.osc_live |= live;
            b.meters[d] = ch.segments;
            b.db10[d] = live.then(|| (ch.db * 10.).round() as i16);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(data: &[u8], depth: u8, out: &mut [Option<f32>; 2]) {
        parse_at(data, depth, out, &mut Default::default(), 0);
    }
    #[test]
    fn clock_types_and_dropout() {
        fn osc(path: &str, tag: u8, value: &[u8]) -> Vec<u8> {
            let mut msg = format!("/djay/turntable2/{path}").into_bytes();
            msg.resize((msg.len() + 4) & !3, 0);
            msg.extend_from_slice(&[44, tag, 0, 0]);
            msg.extend_from_slice(value);
            msg
        }
        let mut clocks = Default::default();
        let data = bundle(&[
            osc("playback/phase", b'f', &0.4f32.to_be_bytes()),
            osc("playback/beat", b'i', &3i32.to_be_bytes()),
            osc("song/duration", b'f', &150f32.to_be_bytes()),
            osc("playback/time", b'd', &143f64.to_be_bytes()),
            osc("playback/bpm", b'f', &128f32.to_be_bytes()),
        ]);
        parse_at(&data, 0, &mut [None; 2], &mut clocks, 100);
        let beat = clocks[1].sample(125);
        assert_eq!(
            (beat.phase, beat.number, beat.left, beat.bpm),
            (Some(0.4), Some(3), Some(7.), Some(128.))
        );
        assert!(clocks[0].sample(125).phase.is_none());
        assert!(clocks[1].sample(500).phase.is_none());
        parse_at(
            &osc("playback/barPhase", b'f', &3.25f32.to_be_bytes()),
            0,
            &mut [None; 2],
            &mut clocks,
            510,
        );
        assert_eq!(clocks[1].sample(515).number, Some(4));
        parse_at(
            &osc("song/loaded", b'i', &0i32.to_be_bytes()),
            0,
            &mut [None; 2],
            &mut clocks,
            516,
        );
        assert!(clocks[1].sample(517).phase.is_none());
    }
    fn msg(d: usize, v: f32) -> Vec<u8> {
        let mut m = PATHS[d].to_vec();
        m.resize((m.len() + 4) & !3, 0);
        m.extend_from_slice(b",f\0\0");
        m.extend_from_slice(&v.to_be_bytes());
        m
    }
    fn bundle(items: &[Vec<u8>]) -> Vec<u8> {
        let mut b = b"#bundle\0".to_vec();
        b.extend_from_slice(&1u64.to_be_bytes());
        for v in items {
            b.extend_from_slice(&(v.len() as u32).to_be_bytes());
            b.extend_from_slice(v);
        }
        b
    }
    #[test]
    fn actual_bundle_addresses_and_malformed_messages() {
        let mut other = msg(0, 0.);
        other[21] = b'3';
        let b = bundle(&[
            msg(0, -6.5),
            other,
            bundle(&[msg(1, -300.), msg(0, f32::NAN)]),
        ]);
        let mut d = [None; 2];
        parse(&b, 0, &mut d);
        assert_eq!(d, [Some(-6.5), Some(-300.)]);
        for n in 0..b.len() {
            parse(&b[..n], 0, &mut [None; 2]);
        }
        let mut bad = b.clone();
        bad[16..20].fill(255);
        let mut d = [None; 2];
        parse(&bad, 0, &mut d);
        assert_eq!(d, [None; 2]);
        let mut bad = msg(0, 1.);
        bad[33] = b'i';
        parse(&bad, 0, &mut d);
        assert_eq!(d, [None; 2]);
    }
    #[test]
    fn db_scale_attack_decay_and_dropout() {
        let mut c = Channel::default();
        for (v, n) in [
            (-300., 0),
            (-48., 1),
            (-12., 5),
            (-6., 7),
            (-0.2, 8),
            (0., 9),
            (24., 9),
        ] {
            assert!(c.update(100, Some(v)));
            assert_eq!(c.segments, n);
        }
        c.update(110, Some(-300.));
        assert_eq!(c.segments, 9);
        c.update(150, None);
        assert_eq!(c.segments, 8);
        c.update(153, Some(0.));
        assert_eq!(c.segments, 9);
        assert!(!c.update(700, None));
        assert_eq!(c.segments, 0);
    }
}
