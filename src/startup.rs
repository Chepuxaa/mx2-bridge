//! One-shot MX2 power-on light sequence. Time is relative to the HID connection.
//! Never generate MIDI, mutate the bridge's live frame, or sleep in the input loop.
use crate::{
    aurora::BLUE,
    bridge::Bridge,
    lights::{Image, DARK, WHITE},
};
// The four motion curves share a 1200-unit timeline. Scale only the lights,
// never the host timeout, controller sampling or MIDI processing.
pub const DEFAULT_MS: u64 = 2700;
const TIMELINE: u64 = 1200;
const LIVE_AFTER_MS: u64 = 12_000;
const LAST_START_MS: u64 = 45_000;

pub fn duration_ms(value: &str) -> u64 {
    value
        .trim_start_matches('\u{feff}')
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|ms| (1200..=6000).contains(ms))
        .unwrap_or(DEFAULT_MS)
}

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub enum Startup {
    #[default]
    Waiting,
    Playing(u64),
    Finished,
    Skipped,
}

impl Startup {
    pub fn frame(&mut self, s: &Bridge, now: u64, input: bool) -> Image {
        self.timed_frame(s, now, input, DEFAULT_MS)
    }
    pub fn timed_frame(&mut self, s: &Bridge, now: u64, input: bool, length_ms: u64) -> Image {
        if matches!(self, Self::Finished | Self::Skipped) {
            return s.frame();
        }
        let decks = s.browse.playing;
        if input
            || decks.contains(&Some(true))
            || s.meters != [0, 0]
            || s.master.iter().flatten().any(|&v| v > 0)
            || s.clip_on
            || s.clip_test
            || s.jogs.iter().any(|w| w.touch || w.ticks != 0)
            || s.down.contains(&true)
            || s.sample_on.iter().flatten().any(|x| *x)
        {
            *self = Self::Skipped;
            return s.frame();
        }
        if *self == Self::Waiting {
            // djay can publish isPlaying well after its window and OSC appear.
            // Show live lights after 12 s but keep the one-shot armed while idle.
            if now >= LAST_START_MS {
                *self = Self::Skipped;
                return s.frame();
            }
            if decks != [Some(false); 2] {
                return if now < LIVE_AFTER_MS { DARK } else { s.frame() };
            }
            *self = Self::Playing(now);
        }
        let Self::Playing(at) = *self else {
            unreachable!()
        };
        let t = now.saturating_sub(at);
        if decks != [Some(false); 2] {
            *self = Self::Skipped;
            return s.frame();
        }
        if t >= length_ms {
            *self = Self::Finished;
            return s.frame();
        }
        let phase = t.saturating_mul(TIMELINE) / length_ms;
        intro(phase / 10 * 10, &s.frame())
    }
}
fn intro(t: u64, live: &Image) -> Image {
    let mut out = DARK;
    for d in 0..2 {
        // The two six-segment strips have mirrored wiring.
        for i in 0..6 {
            let at = i as u64 * 40;
            if t >= at {
                out[74 + d * 6 + i] = match t - at {
                    0..=19 => 44,
                    20..=39 => 45,
                    40..=89 => 47,
                    _ => BLUE,
                };
            }
        }
        // Centre-out white ripple, with a small delay between pad rows.
        for p in 0..8 {
            let col = if d == 0 { 3 - p % 4 } else { p % 4 };
            let at = 300 + (col * 50 + p / 4 * 20) as u64;
            if t >= at && t - at < 130 {
                let v = match t - at {
                    0..=19 | 110..=129 => 0,
                    20..=29 | 90..=109 => 1,
                    30..=39 | 70..=89 => 2,
                    _ => 3,
                };
                out[d * 30 + 20 + p] = WHITE * 4 + v;
            }
        }
        // Independent, fixed-colour VU bars. Never simulate a CLIP event.
        if (600..900).contains(&t) {
            let height = match t - 600 {
                x @ 0..=99 => 1 + x * 9 / 100,
                100..=129 => 9,
                x => 9 - (x - 130) * 9 / 170,
            } as usize;
            let start = 87 + d * 9;
            out[start..start + height].fill(126);
        }
    }
    out[86] = live[86];
    // Stagger the real palette, not a stored snapshot. Low two bits are brightness.
    if t >= 900 {
        for i in 0..74 {
            let k = i % 30;
            let delay = if i >= 60 {
                0
            } else {
                match k {
                    0..=7 => 40,
                    8..=15 => 80,
                    16..=19 => 110,
                    20..=27 => 160 + if i < 30 { 3 - k % 4 } else { k % 4 } * 20,
                    _ => 140,
                }
            };
            let Some(age) = t.checked_sub(900 + delay as u64) else {
                continue;
            };
            let v = live[i];
            out[i] = (v & !3) | ((v & 3).min((age / 20).min(3) as u8));
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    fn stopped() -> Bridge {
        let mut b = Bridge::default();
        for ch in [0x92, 0x93] {
            b.feedback([ch, 90, 0]);
        }
        b
    }
    #[test]
    fn waits_for_both_decks_and_expires_if_djay_never_replies() {
        let mut b = Bridge::default();
        let mut a = Startup::default();
        for ch in [0x92, 0x93] {
            assert_eq!(a.frame(&b, 700, false), DARK);
            b.feedback([ch, 90, 0]);
        }
        assert_eq!(a.frame(&b, 750, false)[74], 44);
        a.frame(&b, 3449, false);
        assert_eq!(a, Startup::Playing(750));
        assert_eq!(a.frame(&b, 3450, false), b.frame());
        assert_eq!(a, Startup::Finished);
        let mut a = Startup::default();
        let cold = Bridge::default();
        assert_eq!(a.frame(&cold, 12000, false), cold.frame());
        assert_eq!(a, Startup::Waiting);
        assert_eq!(a.frame(&b, LAST_START_MS, false), b.frame());
        assert_eq!(a, Startup::Skipped);
    }
    #[test]
    fn delayed_feedback_starts_a_full_intro_once() {
        let mut a = Startup::default();
        let mut b = Bridge::default();
        assert_eq!(a.frame(&b, 11999, false), DARK);
        assert_eq!(a.frame(&b, 12000, false), b.frame());
        b.feedback([0x92, 90, 0]);
        assert_eq!(a.frame(&b, 17500, false), b.frame());
        b.feedback([0x93, 90, 0]);
        assert_eq!(a.timed_frame(&b, 17600, false, 2300)[74], 44);
        assert_eq!(a, Startup::Playing(17600));
        a.timed_frame(&b, 19899, false, 2300);
        assert_eq!(a, Startup::Playing(17600));
        a.timed_frame(&b, 19900, false, 2300);
        assert_eq!(a, Startup::Finished);
        assert_eq!(a.frame(&b, 25000, false), b.frame());
    }
    #[test]
    fn activity_during_slow_start_cancels_the_pending_intro() {
        for reason in 0..4 {
            let mut a = Startup::default();
            let mut b = Bridge::default();
            a.frame(&b, 13000, false);
            match reason {
                0 => b.jogs[0].touch = true,
                1 => b.feedback([0x93, 90, 127]),
                2 => b.meters[0] = 3,
                _ => (),
            }
            a.frame(&b, 14000, reason == 3);
            assert_eq!(a, Startup::Skipped);
            let idle = stopped();
            assert_eq!(a.frame(&idle, 17000, false), idle.frame());
        }
    }
    #[test]
    fn music_input_or_clip_immediately_returns_live_lights() {
        for delay in [0, 100, 820, 1580, 2260, 2699] {
            for reason in 0..8 {
                let mut b = stopped();
                let mut a = Startup::default();
                if delay != 0 {
                    a.frame(&b, 0, false);
                }
                match reason {
                    0 | 1 => b.feedback([0x92 + reason, 90, 127]),
                    2 => b.clip_on = true,
                    3 => b.meters[1] = 1,
                    4 => b.jogs[1].touch = true,
                    5 => b.master[0] = Some(10),
                    6 => b.sample_on[1][3] = true,
                    _ => (),
                }
                assert_eq!(a.frame(&b, delay, reason == 7), b.frame());
                assert_eq!(a, Startup::Skipped);
                b = stopped();
                assert_eq!(a.frame(&b, delay + 2, false), b.frame());
            }
        }
    }
    #[test]
    fn mirrored_ripple_vu_and_fade_have_no_side_effects() {
        let mut b = stopped();
        b.mix_profile = true;
        b.rgb_profile = true;
        b.pads[0][0] = Some(64);
        let mut a = Startup::default();
        let initial = b.clone();
        let mut prev = DARK;
        let mut writes = 0;
        for t in 0..=DEFAULT_MS {
            let f = a.frame(&b, t, false);
            if f != prev {
                writes += 1;
                prev = f
            }
            assert!(f.iter().all(|v| *v <= 127));
            assert_eq!(f[86], 0);
            assert_eq!(f[74..80], f[80..86]);
            assert_eq!(f[87..96], f[96..105]);
            if t < 2025 {
                for p in 0..8 {
                    assert_eq!(f[20 + p], f[50 + (p ^ 3)]);
                }
            }
            match t {
                0 => assert_eq!(f[74..80], [44, 0, 0, 0, 0, 0]),
                675 => assert_eq!(f[74..86], [BLUE; 12]),
                790 => assert_eq!(f[23], WHITE * 4 + 3),
                1600 => assert_eq!(f[87..], [126; 18]),
                2025 => assert_eq!(f[87..], [0; 18]),
                2699 | 2700 => assert_eq!(f, b.frame()),
                _ => (),
            }
        }
        assert!((40..100).contains(&writes));
        assert!(initial == b);
        b.pads[0][0] = Some(71);
        assert_eq!(a.frame(&b, 2800, false), b.frame());
    }
    #[test]
    fn adjustable_duration_preserves_the_four_phases() {
        for v in ["", "1199", "6001", "bad"] {
            assert_eq!(duration_ms(v), 2700)
        }
        assert_eq!(duration_ms("\u{feff}3200\r\n"), 3200);
        let b = stopped();
        for ms in [1200, 2700, 3200, 6000] {
            let mut a = Startup::default();
            a.timed_frame(&b, 0, false, ms);
            assert_eq!(a.timed_frame(&b, ms / 4, false, ms)[23], WHITE * 4);
            assert_eq!(a.timed_frame(&b, ms / 2, false, ms)[87], 126);
            assert_eq!(a.timed_frame(&b, ms * 3 / 4, false, ms)[87], 0);
            assert_eq!(a.timed_frame(&b, ms, false, ms), b.frame());
            assert_eq!(a, Startup::Finished);
        }
    }
    #[test]
    fn play_command_is_delivered_during_intro() {
        let mut b = stopped();
        let mut a = Startup::default();
        let mut messages = vec![];
        b.input(0, |_| Ok(())).unwrap();
        a.frame(&b, 0, false);
        b.input(1 << 29, |m| {
            messages.push(m);
            Ok(())
        })
        .unwrap();
        assert_eq!(messages, [[0x90, 29, 127]]);
        assert_eq!(a.frame(&b, 50, true), b.frame());
    }
}
