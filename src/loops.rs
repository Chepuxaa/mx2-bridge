//! MX2 MOVE and LOOP. All timing, quantization and loop state live in djay.
//! Each deck has its own SHIFT. Only the return from autoLoopOnOff lights LOOP.
use crate::{bridge::Bridge, decode::encoder_delta};
use std::io;

const TURNS: [&str; 4] = ["MOVE", "LOOP", "Шаг MOVE", "LOOP"];
// Notes 64..76 on the feedback channel are the one-hot skipping*Interval states.
const INTERVALS: [&str; 13] = [
    "1/8", "1/4", "1/2", "1", "2", "4", "8", "16", "32", "64", "128", "PHRASE", "LOOP",
];
const ONE_BEAT: u8 = 67;
const FOUR_BEATS: u8 = 69;

impl Bridge {
    pub fn move_label(&self, d: usize) -> Option<&'static str> {
        self.move_interval[d].map(|n| INTERVALS[usize::from(n - 64)])
    }

    fn set_move_interval(&mut self, d: usize, note: u8) {
        self.move_interval[d] = Some(note);
        if (64..=74).contains(&note) && note != ONE_BEAT {
            self.move_saved[d] = Some(note);
        }
    }

    pub(crate) fn move_feedback(&mut self, d: usize, note: u8, active: bool) {
        if active {
            self.set_move_interval(d, note);
        } else if self.move_interval[d] == Some(note) {
            // OFF for the previous interval can arrive after ON for the next one.
            self.move_interval[d] = None;
        }
        self.move_rx[d] += 1;
        self.rx += 1;
    }

    // Both Loop profiles bind shifted CC18 to Beat Jump size. Shifted CC17
    // moves a loop on the earlier profile, so never use that address.
    fn move_size(
        &mut self,
        d: usize,
        delta: i32,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for _ in 0..delta.unsigned_abs() {
            send([0xb2 + d as u8, 18, if delta > 0 { 65 } else { 63 }])?;
            self.tx += 1;
        }
        // Some djay sessions have no interval returns. Track numeric steps
        // from the last known anchor. Leave the label blank outside the grid.
        if let Some(old @ 64..=74) = self.move_interval[d] {
            let target = i32::from(old) + delta;
            if (64..=74).contains(&target) {
                self.set_move_interval(d, target as u8);
                return Ok(());
            }
        }
        self.move_interval[d] = None;
        Ok(())
    }

    pub fn controls(
        &mut self,
        bits: u128,
        encoders: [u8; 6],
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        // Use the SHIFT state from this exact report, even on the first detent.
        self.input(bits, &mut send)?;
        let Some(old) = self.encoders.replace(encoders) else {
            return self.finish_key(bits, &mut send);
        };
        if !self.loop_profile {
            return Ok(());
        }
        self.browse_turn(bits, encoders, old, &mut send)?;
        for d in 0..2 {
            let bank = 2 * usize::from(self.jogs[d].shift);
            for k in 0..2 {
                let i = d * 3 + 1 + k; // skip BROWSE on both sides
                let delta = encoder_delta(encoders[i], old[i]);
                // A half revolution of the four-bit counter is directionless.
                if delta == 0 || delta.abs() >= 8 {
                    continue;
                }
                if self.perf.key_held(d) {
                    self.transpose(d, delta, &mut send)?;
                    continue;
                }
                if k == 0 && bank != 0 {
                    self.move_size(d, delta, &mut send)?;
                } else {
                    // LOOP stays on unshifted CC18, also while SHIFT is held.
                    send([0xb0 + d as u8, 17 + k as u8, (64 + delta) as u8])?;
                    self.tx += 1;
                }
                self.loop_steps[d][bank + k] += u64::from(delta.unsigned_abs());
                self.last_out = format!("{} {}   ·   {:+}", ["A", "B"][d], TURNS[bank + k], delta);
            }
        }
        self.finish_key(bits, &mut send)
    }

    pub(crate) fn loop_keys(
        &mut self,
        bits: u128,
        old: u128,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for d in 0..2 {
            for k in 0..2 {
                let mask = 1u128 << (75 + 3 * d + k);
                if (old ^ bits) & mask == 0 {
                    continue;
                }
                if bits & mask == 0 {
                    self.loop_up(d, k, &mut send)?;
                } else if self.perf.key_held(d) {
                    self.transpose(d, 0, &mut send)?;
                } else if self.loop_profile && self.loop_held[d][k].is_none() {
                    let bank = 2 * usize::from(self.jogs[d].shift);
                    // MOVE only sends the 1-beat shortcut and relative size.
                    // Never send the old unshifted Note 31 (Auto Loop), nor
                    // shifted Note 32 (link jump size to the loop length).
                    let ch = (if k == 0 { d + 2 } else { d }) as u8;
                    send([0x90 + ch, 31 + k as u8, 127])?;
                    self.loop_held[d][k] = Some(ch);
                    self.tx += 1;
                    self.loop_presses[d][bank + k] += 1;
                    if k == 0 {
                        let restore = bank == 0 && self.move_interval[d] == Some(ONE_BEAT);
                        self.set_move_interval(d, ONE_BEAT);
                        if restore {
                            let saved = self.move_saved[d].unwrap_or(FOUR_BEATS);
                            self.move_size(d, i32::from(saved) - i32::from(ONE_BEAT), &mut send)?;
                        }
                        self.last_out = format!(
                            "{} Шаг MOVE · {}",
                            ["A", "B"][d],
                            self.move_label(d).unwrap_or("—")
                        );
                    } else {
                        self.last_out = format!("{} LOOP · петля", ["A", "B"][d]);
                    }
                }
            }
        }
        Ok(())
    }
    fn loop_up(
        &mut self,
        d: usize,
        k: usize,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        // The channel is latched at press time, independent of subsequent SHIFT.
        if let Some(ch) = self.loop_held[d][k] {
            send([0x80 + ch, 31 + k as u8, 0])?;
            self.loop_held[d][k] = None;
            self.tx += 1;
        }
        Ok(())
    }
    pub fn release_loops(
        &mut self,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut failure = None;
        for d in 0..2 {
            for k in 0..2 {
                if let Err(e) = self.loop_up(d, k, &mut send) {
                    failure.get_or_insert(e);
                }
            }
        }
        failure.map_or(Ok(()), Err)
    }
    pub(crate) fn clear_loop_profile(&mut self) {
        self.perf.disconnect();
        self.browse.disconnect();
        self.fx.disconnect();
        self.loop_profile = false;
        self.loop_active = [None; 2];
        self.move_interval = [None; 2];
        self.move_saved = [None; 2];
    }
    pub(crate) fn loop_feedback(&mut self, d: usize, active: bool) {
        self.loop_profile = true;
        self.flux_profile = true;
        self.loop_active[d] = Some(active);
        self.loop_rx[d] += 1;
        self.rx += 1;
        self.last_in = format!(
            "{} LOOP   ·   {}",
            ["A", "B"][d],
            if active { "вкл" } else { "выкл" }
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn apply(b: &mut Bridge, bits: u128, encoders: [u8; 6]) -> Vec<[u8; 3]> {
        let mut out = vec![];
        b.controls(bits, encoders, |m| {
            out.push(m);
            Ok(())
        })
        .unwrap();
        out
    }

    #[test]
    fn seed_and_old_profiles_never_replay_motion_or_held_keys() {
        let mut b = Bridge::default();
        let both = (1 << 75) | (1 << 79);
        b.feedback([0x92, 93, 127]);
        assert!(apply(&mut b, both, [10; 6]).is_empty());
        assert!(apply(&mut b, 0, [11; 6]).is_empty());
        assert!(apply(&mut b, both, [12; 6]).is_empty());
        b.feedback([0x93, 100, 0]);
        assert!(b.loop_profile && b.eq_profile && b.flux_profile && b.mix_profile);
        assert!(apply(&mut b, 0, [12; 6]).is_empty());
        assert_eq!(apply(&mut b, 0, [0, 13, 12, 10, 12, 12]), [[0xb0, 17, 65]]);
        b.feedback([0x92, 92, 0]);
        assert!(!b.loop_profile && b.flux_profile);
        assert!(apply(&mut b, both, [13; 6]).is_empty());
    }

    #[test]
    fn wrapped_counters_shift_per_deck_no_cross_talk_or_browse() {
        let mut b = Bridge::default();
        b.feedback([0x92, 101, 127]);
        assert!(apply(&mut b, 0, [0, 15, 0, 9, 0, 15]).is_empty());
        assert_eq!(
            apply(&mut b, 1 << 12, [1, 0, 15, 7, 15, 0]),
            [
                [0xb2, 18, 65],
                [0xb0, 18, 63],
                [0xb1, 17, 63],
                [0xb1, 18, 65]
            ]
        );
        assert_eq!(
            apply(&mut b, 1 << 42, [1, 14, 2, 7, 2, 14]),
            [
                [0xb0, 17, 62],
                [0xb0, 18, 67],
                [0xb3, 18, 65],
                [0xb3, 18, 65],
                [0xb3, 18, 65],
                [0xb1, 18, 62]
            ]
        );
        assert!(apply(&mut b, 0, [0, 14, 2, 5, 2, 14]).is_empty());
        assert!(apply(&mut b, 0, [0, 6, 10, 5, 10, 6]).is_empty());
        assert_eq!(b.loop_steps, [[2, 3, 1, 1], [1, 1, 3, 2]]);
        assert_eq!(b.tx, 10);
    }

    #[test]
    fn press_and_release_across_shift_and_profile_change() {
        for d in 0..2 {
            let mut b = Bridge::default();
            let keys = (1 << (75 + 3 * d)) | (1 << (76 + 3 * d));
            let shift = 1 << (12 + 30 * d);
            let side = d as u8;
            b.feedback([0x92 + side, 32, 0]);
            b.feedback([0x92 + side, FOUR_BEATS, 127]);
            assert!(apply(&mut b, keys, [0; 6]).is_empty());
            assert!(apply(&mut b, 0, [0; 6]).is_empty());
            assert_eq!(
                apply(&mut b, keys, [0; 6]),
                [[0x92 + side, 31, 127], [0x90 + side, 32, 127]]
            );
            assert!(apply(&mut b, keys | shift, [0; 6]).is_empty());
            assert_eq!(
                apply(&mut b, shift, [0; 6]),
                [[0x82 + side, 31, 0], [0x80 + side, 32, 0]]
            );
            assert_eq!(
                apply(&mut b, shift | keys, [0; 6]),
                [[0x92 + side, 31, 127], [0x90 + side, 32, 127]]
            );
            assert!(apply(&mut b, keys, [0; 6]).is_empty());
            b.feedback([0x92 + side, 29, 127]);
            assert!(!b.loop_profile && !b.flux_profile);
            let mut off = vec![];
            b.release_loops(|m| {
                off.push(m);
                Ok(())
            })
            .unwrap();
            assert_eq!(off, [[0x82 + side, 31, 0], [0x80 + side, 32, 0]]);
            b.feedback([0x92 + side, 101, 127]);
            assert!(apply(&mut b, 0, [0; 6]).is_empty());
            assert_eq!(b.loop_presses[d], [1; 4]);
            assert_eq!(b.tx, 8);
        }
    }

    #[test]
    fn move_press_uses_actual_interval_and_keeps_loop_active() {
        let mut b = Bridge::default();
        let shift = 1 << 12;
        let both = (1 << 75) | (1 << 78);
        assert!(apply(&mut b, 0, [0; 6]).is_empty());
        b.feedback([0x92, 32, 127]);
        b.feedback([0x93, 32, 0]);
        let lights = b.frame();
        b.feedback([0x92, 75, 127]);
        b.feedback([0x93, 67, 127]);
        assert_eq!(
            [b.move_label(0), b.move_label(1)],
            [Some("PHRASE"), Some("1")]
        );
        assert_eq!(
            apply(&mut b, both, [0; 6]),
            [
                [0x92, 31, 127],
                [0x93, 31, 127],
                [0xb3, 18, 65],
                [0xb3, 18, 65]
            ]
        );
        b.feedback([0x92, 67, 127]);
        b.feedback([0x92, 75, 0]);
        b.feedback([0x93, 76, 127]);
        b.feedback([0x83, 67, 64]);
        assert_eq!(
            [b.move_label(0), b.move_label(1)],
            [Some("1"), Some("LOOP")]
        );
        assert!(apply(&mut b, both | shift, [0; 6]).is_empty());
        assert_eq!(apply(&mut b, 0, [0; 6]), [[0x82, 31, 0], [0x83, 31, 0]]);
        assert_eq!(
            apply(&mut b, both, [0; 6]),
            [
                [0x92, 31, 127],
                [0xb2, 18, 65],
                [0xb2, 18, 65],
                [0x93, 31, 127]
            ]
        );
        assert_eq!(apply(&mut b, 0, [0; 6]), [[0x82, 31, 0], [0x83, 31, 0]]);
        assert_eq!(apply(&mut b, shift | (1 << 75), [0; 6]), [[0x92, 31, 127]]);
        assert_eq!(apply(&mut b, 0, [0; 6]), [[0x82, 31, 0]]);
        assert_eq!(b.frame(), lights);
        assert_eq!(b.loop_active, [Some(true), Some(false)]);
    }

    #[test]
    fn no_feedback_shift_move_sets_jump_size_loop_is_always_independent() {
        for d in 0..2 {
            let mut b = Bridge::default();
            let shift = 1u128 << (12 + 30 * d);
            let push = 1u128 << (75 + 3 * d);
            let mut pos = [0; 6];
            let side = d as u8;
            b.feedback([0x92 + side, 101, 127]);
            apply(&mut b, 0, pos);
            let press = [0x92 + side, 31, 127];
            let release = [0x82 + side, 31, 0];
            let up = [0xb2 + side, 18, 65];
            assert_eq!(apply(&mut b, push, pos), [press]);
            assert_eq!(apply(&mut b, 0, pos), [release]);
            assert_eq!(b.move_label(d), Some("1"));
            pos[d * 3 + 1] = 3;
            assert_eq!(apply(&mut b, shift, pos), [up; 3]);
            assert_eq!(b.move_label(d), Some("8"));
            pos[d * 3 + 2] = 1;
            assert_eq!(apply(&mut b, shift, pos), [[0xb0 + side, 18, 65]]);
            pos[d * 3 + 1] = 4;
            assert_eq!(apply(&mut b, 0, pos), [[0xb0 + side, 17, 65]]);
            assert_eq!(b.move_label(d), Some("8"));
            assert_eq!(apply(&mut b, push, pos), [press]);
            assert_eq!(apply(&mut b, 0, pos), [release]);
            assert_eq!(apply(&mut b, push, pos), [press, up, up, up]);
            assert_eq!(apply(&mut b, 0, pos), [release]);
            assert_eq!(b.move_label(d), Some("8"));
            assert_eq!(b.move_label(1 - d), None);
            assert_eq!(b.move_rx, [0, 0]);
        }
    }

    #[test]
    fn step_feedback_does_not_confuse_gains_meters_or_old_banks() {
        let mut b = Bridge::default();
        b.feedback([0x92, 101, 127]);
        for n in 64..=76 {
            b.feedback([0x93, n, 127]);
            b.feedback([0x90, n, 127]);
            b.feedback([0x94, n, 127]);
            assert_eq!(b.move_label(1), Some(INTERVALS[usize::from(n - 64)]));
            assert_eq!(b.move_label(0), None);
        }
        b.feedback([0x93, 76, 0]);
        assert_eq!(b.move_label(1), None);
        b.feedback([0x93, 67, 127]);
        b.feedback([0xb0, 64, 127]);
        b.feedback([0xb0, 65, 123]);
        assert_eq!(b.move_rx, [0, 15]);
        assert_eq!(b.move_label(1), Some("1"));
        b.feedback([0x92, 93, 0]);
        assert_eq!(b.move_label(1), None);
    }

    #[test]
    fn active_loop_feedback_only_changes_its_bottom_corners() {
        let mut b = Bridge::default();
        b.feedback([0x92, 100, 127]);
        b.feedback([0x93, 101, 127]);
        assert_eq!(b.led, [None, Some(true), Some(true), None]);
        let mut expected = b.frame();
        b.feedback([0x90, 32, 127]);
        b.feedback([0x92, 31, 127]);
        b.feedback([0xb2, 32, 64]); // gain, not a loop
        assert_eq!(b.loop_active, [None; 2]);
        for (d, at) in [(0, 74), (1, 80)] {
            b.feedback([0x92 + d, 32, 127]);
            let normal = expected;
            expected[at] = 30;
            expected[at + 5] = 30;
            assert_eq!(b.frame(), expected);
            b.feedback([0x82 + d, 32, 80]);
            expected = normal;
            assert_eq!(b.frame(), normal);
        }
        b.feedback([0x92, 32, 127]);
        b.feedback([0x92, 8, 127]);
        assert!(b.loop_profile);
        b.feedback([0x94, 13, 0]);
        assert!(!b.loop_profile);
        assert_eq!(b.loop_active, [None; 2]);
    }
}
