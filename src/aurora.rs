//! Native MX2 bottom strips. Only the twelve bytes at 74..86 are replaced.
//! Render on a monotonic timeline; the rest of the LED report stays event-driven.
use crate::{bridge::Bridge, lights::WHITE, meter::Beat};
pub const BLUE: u8 = crate::lights::lit(11);
const RED: u8 = crate::lights::lit(1);
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Bottom {
    pub pixels: Option<[u8; 12]>,
    pub phase: [Option<u16>; 2],
    pub beat: [Option<u8>; 2],
    pub bpm: [Option<u16>; 2],
    pub left: [Option<u32>; 2],
    pub warning: [bool; 2],
}
#[derive(Default)]
struct Motion {
    warning_at: Option<u64>,
    ticks: Option<i64>,
    scratch_at: Option<u64>,
    scratch_dir: f32,
    travel: f32,
    previous_phase: Option<f32>,
}
#[derive(Default)]
pub struct Renderer {
    decks: [Motion; 2],
    last: Option<u64>,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blue_is_constant_on_play_pause_and_cue() {
        let mut b = Bridge::default();
        let mut r = Renderer::default();
        b.feedback([0x92, 119, 127]);
        b.clip_on = true;
        for i in 0..10 {
            b.feedback([0x92, 90, if i % 2 == 0 { 127 } else { 0 }]);
            b.feedback([0x92, 0, 64 + i]);
            b.sliders[2] = Some(i as u16 * 450);
            b.db10[0] = Some(-10 * i16::from(i));
            let before = b.frame();
            r.tick(&mut b, i as u64 * 120, [Beat::default(); 2]);
            let f = b.frame();
            assert_eq!(f[..74], before[..74]);
            assert_eq!(f[86..], before[86..]);
            assert_eq!(f[74..86], [BLUE; 12]);
        }
    }
    #[test]
    fn loop_runs_in_mirror_symmetry_across_six_side_leds() {
        let mut b = Bridge::default();
        let mut r = Renderer::default();
        b.loop_active = [Some(true); 2];
        b.browse.playing = [Some(true); 2];
        // One turn in four beats. Both strips are wired in opposite directions.
        for step in 0..=24 {
            let beat = Beat {
                phase: Some((step % 6) as f32 / 6.),
                ..Beat::default()
            };
            r.tick(&mut b, step * 80, [beat; 2]);
            let f = b.frame();
            assert_eq!(f[74..80], f[80..86]);
            if step % 4 == 0 {
                let expected = (step as usize / 4) % 6;
                for base in [74, 80] {
                    let peak = (0..6).max_by_key(|i| f[base + i]).unwrap();
                    assert_eq!(peak, expected);
                }
            }
        }
    }
    #[test]
    fn reverse_wave_keeps_original_hardware_order() {
        let mut b = Bridge::default();
        let mut r = Renderer::default();
        for d in 0..2 {
            b.flux_down[d][1] = true;
        }
        for step in 0..6 {
            r.tick(&mut b, step * 125, [Beat::default(); 2]);
            let f = b.frame();
            let right = (6 - step as usize) % 6;
            assert_eq!(f[80 + right], light(2, 0.98));
            for i in 0..6 {
                assert_eq!(f[79 - i], f[80 + i]);
            }
        }
    }
    #[test]
    fn scratch_reverses_only_left_strip_including_white_tail() {
        let mut b = Bridge::default();
        let mut r = Renderer::default();
        r.tick(&mut b, 0, [Beat::default(); 2]);
        for (index, step) in (1i64..=6).chain((-1i64..=5).rev()).enumerate() {
            for jog in &mut b.jogs {
                jog.scratch = true;
                jog.ticks = step * 160;
            }
            r.tick(&mut b, 30 * (index + 1) as u64, [Beat::default(); 2]);
            let f = b.frame();
            let right = step.rem_euclid(6) as usize;
            let behind = (right + if index < 6 { 5 } else { 1 }) % 6;
            for (head, tail) in [(80 + right, 80 + behind), (79 - right, 79 - behind)] {
                assert_eq!(f[head] / 4, WHITE);
                assert_eq!(f[tail] / 4, WHITE);
                assert!(f[head] > f[tail]);
            }
        }
    }
    #[test]
    fn end_warning_alternates_and_resets_on_pause_seek_loop_and_missing_time() {
        for d in 0..2 {
            let mut b = Bridge::default();
            let mut r = Renderer::default();
            let mut tick = |b: &mut Bridge, now, left| {
                let mut beats = [Beat::default(); 2];
                beats[d].left = left;
                r.tick(b, now, beats);
                let f = b.frame();
                let at = 74 + 6 * d;
                assert_eq!(f[80 - 6 * d..86 - 6 * d], [BLUE; 6]);
                <[u8; 6]>::try_from(&f[at..at + 6]).unwrap()
            };
            b.browse.playing[d] = Some(true);
            assert_eq!(tick(&mut b, 0, Some(30.01)), [BLUE; 6]);
            assert_eq!(tick(&mut b, 40, Some(30.)), [RED; 6]);
            assert_eq!(tick(&mut b, 500, Some(29.54)), [BLUE; 6]);
            assert_eq!(tick(&mut b, 1040, Some(29.)), [RED; 6]);
            b.loop_active[d] = Some(true);
            assert!(tick(&mut b, 1080, Some(28.))
                .iter()
                .all(|v| matches!(v / 4, 7 | 8)));
            b.loop_active[d] = None;
            assert_eq!(tick(&mut b, 1120, Some(5.)), [RED; 6]);
            b.browse.playing[d] = Some(false);
            assert_eq!(tick(&mut b, 1150, Some(5.)), [BLUE; 6]);
            b.browse.playing[d] = Some(true);
            assert_eq!(tick(&mut b, 1180, Some(3.)), [RED; 6]);
            for (t, left) in [(1200, Some(71.)), (1240, Some(0.)), (1280, None)] {
                assert_eq!(tick(&mut b, t, left), [BLUE; 6]);
            }
            assert_eq!(b.tx, 0);
        }
    }
}
fn light(hue: u8, strength: f32) -> u8 {
    4 * hue + (strength.clamp(0., 1.) * 3.).round() as u8
}
fn age(now: u64, time: Option<u64>) -> f32 {
    time.map_or(f32::INFINITY, |t| now.saturating_sub(t) as f32 / 1000.)
}
fn ring(x: f32) -> f32 {
    let p = x.rem_euclid(6.);
    p.min(6. - p)
}
impl Renderer {
    pub fn tick(&mut self, b: &mut Bridge, now: u64, beats: [Beat; 2]) {
        if self.last.is_some_and(|last| now.saturating_sub(last) < 20) {
            return;
        }
        let dt = self
            .last
            .map_or(0.02, |ms| (now.saturating_sub(ms) as f32 / 1000.).min(0.1));
        self.last = Some(now);
        let mut pixels = [0; 12];
        for (d, beat) in beats.into_iter().enumerate() {
            let playing =
                b.browse.playing[d].unwrap_or_else(|| b.db10[d].is_some_and(|db| db > -580));
            b.bottom.phase[d] = beat.phase.map(|v| (v * 1000.).round() as u16);
            b.bottom.beat[d] = beat.number;
            b.bottom.bpm[d] = beat.bpm.map(|v| v.round() as u16);
            b.bottom.left[d] = beat.left.map(|v| v.ceil() as u32);
            b.bottom.warning[d] = playing
                && b.loop_active[d] != Some(true)
                && beat.left.is_some_and(|s| s > 0. && s <= 30.);
            let mut strip = self.decks[d].render(b, d, playing, beat, now, dt);
            // The six LEDs on the left are mounted in reverse order.
            // Correct the entire strip once, after compositing all effects.
            if d == 0 {
                strip.reverse();
            }
            pixels[d * 6..d * 6 + 6].copy_from_slice(&strip);
        }
        b.bottom.pixels = Some(pixels);
    }
}

impl Motion {
    fn render(
        &mut self,
        b: &Bridge,
        d: usize,
        playing: bool,
        beat: Beat,
        now: u64,
        dt: f32,
    ) -> [u8; 6] {
        let t = (now % 3_600_000) as f32 / 1000.;
        let blink = if b.bottom.warning[d] {
            now.saturating_sub(*self.warning_at.get_or_insert(now)) % 1000 < 350
        } else {
            self.warning_at = None;
            false
        };
        let wheel = &b.jogs[d];
        let ticks = wheel.ticks;
        let delta = ticks - self.ticks.replace(ticks).unwrap_or(ticks);
        if wheel.scratch && delta != 0 {
            self.scratch_dir = delta.signum() as f32;
            self.scratch_at = Some(now);
        }
        let scratch = age(now, self.scratch_at);
        let needle = ticks.rem_euclid(960) as f32 / 160.;
        let phase = beat.phase.filter(|_| playing);
        let travel = if let (Some(p), Some(prev)) = (phase, self.previous_phase) {
            let diff = (p - prev + 0.5).rem_euclid(1.) - 0.5;
            if diff.abs() <= 0.32 {
                diff.abs()
            } else {
                0.
            }
        } else {
            dt * if playing {
                beat.bpm.unwrap_or(96.) / 60.
            } else {
                0.44
            }
        };
        self.previous_phase = phase;
        self.travel = (self.travel + travel).rem_euclid(48.);
        let downbeat = beat.number == Some(1);
        let beat_energy = phase.map_or(0., |p| (-p * 5.7).exp() * if downbeat { 1. } else { 0.64 });
        let pulse = beat_energy;
        let rev = b.flux_down[d][1] || b.flux_led[d][1] == Some(true);
        let looping = b.loop_active[d] == Some(true);
        std::array::from_fn(|i| {
            let x = if d == 0 { 5 - i } else { i } as f32;
            let mut pixel = if blink { RED } else { BLUE };
            if looping {
                let w = (1. - ring(x - self.travel * 1.5) / 2.4).max(0.);
                pixel = light(if w > 0.5 { 8 } else { 7 }, 0.16 + 0.71 * w + 0.12 * pulse);
            }
            if rev {
                // Preserve the original REV direction on both sides.
                let w = (1. - ring(i as f32 + t * 8.) / 2.5).max(0.);
                pixel = light(if w > 0.75 { 2 } else { 1 }, 0.22 + 0.76 * w);
            }
            if scratch < 0.29 {
                let tail = ((needle - i as f32) * self.scratch_dir + 0.5).rem_euclid(6.);
                let strength = (1. - tail / 3.3).max(0.) * (1. - scratch / 0.29);
                if strength > 0.12 {
                    pixel = light(WHITE, strength);
                }
            }
            pixel
        })
    }
}
