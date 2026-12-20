//! Local pad banks with independent feedback and explicit press/release pairing.
use crate::{
    bridge::Bridge,
    lights::{lit, Image},
};
use std::io;

const STEM_HUES: [u8; 4] = [14, 9, 7, 1];
const SYNC_BLUE: u8 = 11;
const STEMS_YELLOW: u8 = 5;
const ROLL_ORANGE: u8 = 3;
pub const ROLL_LENGTHS: [&str; 8] = ["1/32", "1/16", "1/8", "1/4", "1/2", "1", "2", "4"];
fn key(d: usize, n: u8, on: bool) -> [u8; 3] {
    [
        (if on { 0x90 } else { 0x80 }) + d as u8,
        n,
        if on { 127 } else { 0 },
    ]
}
impl Bridge {
    pub(crate) fn reset_roll(&mut self) {
        self.roll_profile = false;
        self.roll_mode = [false; 2];
        self.roll_on = [[false; 8]; 2];
    }
    fn bank_mask(&self) -> u32 {
        let keys = if self.roll_profile {
            15
        } else if self.sampler_profile {
            7
        } else {
            3
        };
        keys << 16
    }
    pub(crate) fn reset_sampler(&mut self) {
        self.reset_roll();
        self.sampler_profile = false;
        self.sampler_mode = [false; 2];
        self.sample_on = [[false; 8]; 2];
    }
    // Bits 0 and 1 are SYNC and MST. State 3 consumes the entire chord
    // until both keys are up, even if a key bounces or is pressed again.
    fn tempo_keys(
        &mut self,
        d: usize,
        prev: u8,
        now: u8,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        let held = self.perf.tempo_held[d];
        if prev == now || held == 3 {
            if now == 0 {
                self.perf.tempo_held[d] = 0;
            }
            return Ok(());
        }
        if held == 0 && prev != 0 {
            // A button was held at startup or across a profile change.
            if self.sync_down[d] && now & 1 == 0 {
                send(key(d, 13, false))?;
                self.tx += 1;
                self.sync_down[d] = false;
            }
            return Ok(());
        }
        self.perf.tempo_held[d] = now;
        let note = match (held, now) {
            (_, 3) => 15,
            (1, 0 | 2) => 13,
            (2, 0 | 1) => 14,
            _ => return Ok(()),
        };
        for on in [true, false] {
            send(key(d, note, on))?;
            self.tx += 1;
        }
        let deck = ["A", "B"][d];
        if note == 13 {
            self.sync_hits[d] += 1;
            self.last_out = format!("{deck} SYNC");
        } else {
            self.perf.tempo_hits[d][usize::from(note - 14)] += 1;
            self.perf.show(
                format!("{deck} · {}", if note == 14 { "MST" } else { "MST + SYNC" }),
                if note == 14 {
                    "Задать ведущую деку"
                } else {
                    "Сброс темпа до 0%"
                },
            );
        }
        Ok(())
    }
    pub(crate) fn pro_keys(
        &mut self,
        bits: u128,
        old: u128,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        if !self.pro_profile {
            return Ok(());
        }
        for d in 0..2 {
            let k = (bits >> (30 * d)) as u32;
            let prev = (old >> (30 * d)) as u32;
            let fresh = k & !prev;
            let bank = fresh & self.bank_mask();
            if k & (1 << 12) == 0 || bank != 0 {
                self.shift_ready[d] = false;
            } else if fresh & (1 << 12) != 0 {
                self.shift_ready[d] =
                    !self.stems_mode[d] && !self.sampler_mode[d] && !self.roll_mode[d];
            }
            let shifted = k & (1 << 12) != 0;
            if self.roll_mode[d]
                && (bank == 1 << 16 || bank == 1 << 17 || (bank == 1 << 18 && !shifted))
            {
                self.stop_roll(d, &mut send)?;
            }
            if bank == 1 << 19 && !shifted {
                for down in [true, false] {
                    send(key(d, 19, down))?;
                    self.tx += 1;
                }
                self.sampler_mode[d] = false;
                self.stems_mode[d] = false;
                self.roll_mode[d] = true;
                self.last_out = format!("{} · FLUX LOOP", ["A", "B"][d]);
            }
            if bank == 1 << 18 && self.sampler_profile {
                let panel = k & (1 << 12) != 0;
                let (side, n) = if panel { (0, 59) } else { (d, 18) };
                for down in [true, false] {
                    send(key(side, n, down))?;
                    self.tx += 1;
                }
                if !panel {
                    self.roll_mode[d] = false;
                    self.sampler_mode[d] = true;
                    self.stems_mode[d] = false;
                }
                self.last_out = if panel {
                    "SAMPLER · панель".into()
                } else {
                    format!("{} · SAMPLER", ["A", "B"][d])
                };
            }
            if bank == 1 << 16 || bank == 1 << 17 {
                let mode = if bank == 1 << 17 { 1 } else { 0 };
                let second = shifted
                    && (self.stems_mode[d]
                        || self.sampler_mode[d]
                        || self.roll_mode[d]
                        || !self.cue_second[d]);
                self.roll_mode[d] = false;
                self.sampler_mode[d] = false;
                self.stems_mode[d] = mode == 1;
                // Mirror the bank on screen. Trigger each selection once.
                for n in [16 + mode, 56 + mode] {
                    send(key(d, n, true))?;
                    send(key(d, n, false))?;
                    self.tx += 2;
                }
                if mode == 0 && self.cue_profile {
                    // The native page only mirrors the selection. Pad MIDI always
                    // addresses an absolute cue, including when djay is on another page.
                    if self.cue_page_reply[d].unwrap_or(self.cue_second[d]) != second {
                        send(key(d, 58, true))?;
                        send(key(d, 58, false))?;
                        self.tx += 2;
                    }
                    self.set_cue_bank(d, second);
                    self.last_out = format!(
                        "{} HOT CUE {}",
                        ["A", "B"][d],
                        if second { "9–16" } else { "1–8" }
                    );
                }
            }
            if self.perf.mst_profile {
                self.tempo_keys(
                    d,
                    ((prev >> 13) & 3) as u8,
                    ((k >> 13) & 3) as u8,
                    &mut send,
                )?;
            } else if (k ^ prev) & (1 << 13) != 0 {
                let on = k & (1 << 13) != 0;
                if on != self.sync_down[d] {
                    send(key(d, 13, on))?;
                    self.sync_down[d] = on;
                    self.tx += 1;
                    if on {
                        self.sync_hits[d] += 1;
                    }
                    self.last_out = format!(
                        "{} SYNC   ·   {}",
                        ["A", "B"][d],
                        if on {
                            "нажата"
                        } else {
                            "отпущена"
                        }
                    );
                }
            }
        }
        Ok(())
    }
    pub fn release_sync(
        &mut self,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for d in 0..2 {
            if self.sync_down[d] {
                send(key(d, 13, false))?;
                self.sync_down[d] = false;
                self.tx += 1;
            }
        }
        Ok(())
    }
    pub(crate) fn press_note(&self, d: usize, p: usize, bits: u128, old: u128) -> Option<u8> {
        if !self.mix_profile {
            return None;
        }
        let local = bits >> (d * 30);
        let previous = old >> (d * 30);
        if self.pro_profile && (local & !previous) & u128::from(self.bank_mask()) != 0 {
            return None;
        }
        if self.roll_profile && self.roll_mode[d] {
            return (!self.jogs[d].shift).then_some(48 + p as u8);
        }
        if self.sampler_profile && self.sampler_mode[d] {
            return (!self.jogs[d].shift).then_some(40 + p as u8);
        }
        if self.jogs[d].shift {
            // No deletion from a startup hold, a simultaneous press, a mode
            // transition or a pad in the other bank. Require djay's assignment.
            if self.pro_profile
                && !self.stems_mode[d]
                && self.shift_ready[d]
                && previous & (1 << 12) != 0
                && self.pads[d][p].unwrap_or(0) != 0
            {
                return Some(if self.cue_second[d] { 32 } else { 8 } + p as u8);
            }
            return None;
        }
        Some(if self.pro_profile && self.stems_mode[d] {
            16 + p as u8
        } else if self.cue_second[d] {
            24 + p as u8
        } else {
            p as u8
        })
    }

    pub(crate) fn pro_feedback(&mut self, d: usize, n: u8, on: bool) {
        self.rx += 1;
        if n == 13 {
            self.sync_led[d] = Some(on);
        } else {
            self.stems[d][(n - 16) as usize] = Some(on);
        }
        self.last_in = format!(
            "{} {}   ·   {}",
            ["A", "B"][d],
            if n == 13 { "SYNC" } else { "STEMS" },
            if on { "вкл" } else { "выкл" }
        );
    }
    pub(crate) fn pro_lights(&self, image: &mut Image) {
        for d in 0..2 {
            if self.osc_live {
                let start = 87 + 9 * d;
                image[start..start + usize::from(self.meters[d].min(9))].fill(126);
            }
            if !self.pro_profile {
                continue;
            }
            let base = 30 * d;
            image[base + 13] = if self.sync_led[d] == Some(true) {
                lit(SYNC_BLUE)
            } else {
                4 * SYNC_BLUE
            };
            image[base + 17] = 4 * STEMS_YELLOW;
            if self.roll_profile {
                image[base + 19] = 4 * ROLL_ORANGE;
                if self.roll_mode[d] {
                    image[base + 16] = 44;
                    image[base + 18] = 4 * 9;
                    image[base + 19] = lit(ROLL_ORANGE);
                    for p in 0..8 {
                        image[base + 20 + p] = 4 * ROLL_ORANGE
                            + if self.pad_note[d][p] == Some(48 + p as u8) || self.roll_on[d][p] {
                                3
                            } else {
                                0
                            };
                    }
                    continue;
                }
            }
            if self.sampler_profile {
                const CYAN: u8 = 9;
                image[base + 18] = 4 * CYAN;
                if self.sampler_mode[d] {
                    image[base + 16] = 44;
                    image[base + 18] = lit(CYAN);
                    for p in 0..8 {
                        image[base + 20 + p] = if self.pad_down[d][p] {
                            lit(crate::lights::WHITE)
                        } else if self.sample_on[d][p] {
                            4 * CYAN + 3
                        } else {
                            4 * CYAN
                        };
                    }
                    continue;
                }
            }
            if self.stems_mode[d] {
                image[base + 16] = 44;
                image[base + 17] = lit(STEMS_YELLOW);
                for p in 0..8 {
                    let level = if self.pad_down[d][p] {
                        3
                    } else if self.stems[d][p] == Some(true) {
                        2
                    } else {
                        0
                    };
                    image[base + 20 + p] = 4 * STEM_HUES[p % 4] + level;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(b: &mut Bridge, seq: &[u128]) -> Vec<[u8; 3]> {
        let mut out = vec![];
        for &bits in seq {
            b.input(bits, |m| {
                out.push(m);
                Ok(())
            })
            .unwrap();
        }
        out
    }
    #[test]
    fn roll_hold_overlap_layers_and_shift() {
        for d in 0..2 {
            let mut b = Bridge::default();
            let ch = 0x90 + d as u8;
            let shift = 1u128 << (12 + 30 * d);
            let roll = shift << 7;
            let pad = roll << 1;
            b.feedback([ch + 2, 121, 127]);
            assert!(run(&mut b, &[0, roll, 0]).is_empty());
            b.feedback([ch + 2, 123, 127]);
            b.feedback([ch + 2, 0, 66]);
            assert!(run(&mut b, &[shift, shift | roll, shift, shift | pad, 0]).is_empty());
            assert!(!b.roll_mode[d]);
            assert_eq!(
                run(&mut b, &[roll | pad, 0]),
                [[ch, 19, 127], [ch - 16, 19, 0]]
            );
            assert!(b.roll_mode[d] && !b.roll_mode[1 - d]);
            assert_eq!(b.frame()[19 + 30 * d], lit(ROLL_ORANGE));
            assert_eq!(&b.frame()[20 + 30 * d..28 + 30 * d], &[12; 8]);
            assert!(run(&mut b, &[shift, shift | pad, 0, shift, shift | roll, 0]).is_empty());
            assert_eq!(b.clear_tx[d], 0);
            let next = pad << 7;
            assert_eq!(
                run(&mut b, &[pad, pad, pad | next, next]),
                [[ch + 6, 48, 127], [ch - 10, 48, 0], [ch + 6, 55, 127]]
            );
            assert_eq!(b.frame()[27 + 30 * d], 15);
            assert_eq!(run(&mut b, &[next | shift, shift, 0]), [[ch - 10, 55, 0]]);
            for mode in [shift << 4, shift << 5, shift << 6] {
                run(&mut b, &[roll, 0, pad]);
                let notes = run(&mut b, &[pad | mode, mode, 0]);
                assert_eq!(notes[0], [ch - 10, 48, 0]);
                assert_eq!(notes.iter().filter(|n| n[0] == ch - 10).count(), 1);
                assert!(!b.roll_mode[d]);
                assert_eq!(b.pad_down[d], [false; 8]);
            }
            run(&mut b, &[roll, 0, pad]);
            let mut out = vec![];
            b.release_pads(|m| {
                out.push(m);
                Ok(())
            })
            .unwrap();
            assert_eq!(out, [[ch - 10, 48, 0]]);
            b.feedback([ch + 2, 121, 0]);
            assert!(!b.roll_profile && !b.roll_mode[d] && b.sampler_profile);
        }
    }
    #[test]
    fn simultaneous_rolls_are_independent() {
        let mut b = Bridge::default();
        b.feedback([0x92, 122, 127]);
        let a = 1u128 << 19;
        let both = a | (a << 30);
        run(&mut b, &[0, both, 0]);
        assert_eq!(
            run(&mut b, &[both << 1, a << 1, 0]),
            [
                [0x96, 48, 127],
                [0x97, 48, 127],
                [0x87, 48, 0],
                [0x86, 48, 0]
            ]
        );
        assert_eq!(b.roll_hits, [1, 1]);
    }
    #[test]
    fn pattern_splits_decks_guards_cues_and_releases_original_sample() {
        for d in 0..2 {
            let mut b = Bridge::default();
            let shift = 1u128 << (12 + 30 * d);
            let hot = shift << 4;
            let pattern = shift << 6;
            let pad = shift << 8;
            let ch = 0x90 + d as u8;
            b.feedback([ch + 2, 119, 127]);
            assert!(run(&mut b, &[0, pattern, 0]).is_empty());
            b.feedback([ch + 2, 121, 127]);
            b.feedback([ch + 2, 0, 66]);
            assert_eq!(
                run(&mut b, &[pattern | pad, 0]),
                [[ch, 18, 127], [ch - 16, 18, 0]]
            );
            assert!(b.sampler_mode[d] && !b.sampler_mode[1 - d]);
            assert_eq!(b.frame()[18 + 30 * d], lit(9));
            assert_eq!(b.frame()[20 + 30 * d], 36);
            b.feedback([ch + 6, 40, 127]);
            assert_eq!(b.frame()[20 + 30 * d], 39);
            assert!(run(&mut b, &[shift, shift | pad, 0]).is_empty());
            assert_eq!(
                run(&mut b, &[shift, shift | pattern, 0]),
                [[0x90, 59, 127], [0x80, 59, 0]]
            );
            let commands = run(&mut b, &[pad, pad | hot, 0]);
            assert_eq!(commands[0], [ch + 6, 40, 127]);
            assert_eq!(commands.last(), Some(&[ch - 10, 40, 0]));
            assert_eq!(b.pads[d][0], Some(66));
            assert!(!b.sampler_mode[d]);
            assert_eq!(b.clear_tx[d], 0);
            run(&mut b, &[pattern, 0, hot << 1, 0]);
            assert!(b.stems_mode[d] && !b.sampler_mode[d]);
            run(&mut b, &[pattern, 0]);
            b.feedback([ch + 2, 119, 0]);
            assert!(!b.sampler_profile && !b.sampler_mode[d]);
        }
    }
    #[test]
    fn both_cue_banks_both_decks_and_latched_release() {
        for d in 0..2 {
            let mut b = Bridge::default();
            let ch = 0x90 + d as u8;
            b.feedback([ch + 2, 119, 127]);
            let shift = 1u128 << (12 + 30 * d);
            let hot = shift << 4;
            let pad = shift << 8;
            for i in 0..8 {
                b.feedback([ch + 2, i, 64 + i]);
                b.feedback([ch + 2, 54 + i, 80 + i]);
            }
            let old = b.frame();
            let start = run(&mut b, &[0, shift, shift | hot, shift, shift | pad, 0]);
            assert_eq!(start.len(), 6);
            assert_eq!(&start[4..], [[ch, 58, 127], [ch - 16, 58, 0]]);
            assert!(b.cue_second[d] && !b.cue_second[1 - d]);
            assert_ne!(b.frame()[16 + 30 * d], old[16 + 30 * d]);
            b.feedback([ch + 2, 91, 127]);
            b.feedback([ch + 2, 0, 66]);
            assert_eq!(b.pads[d][0], Some(80));
            for i in 0..8 {
                let bit = pad << i;
                let start = run(&mut b, &[bit, 0, shift, shift | bit, 0]);
                assert_eq!(
                    start,
                    [
                        [ch + 6, 24 + i, 127],
                        [ch - 10, 24 + i, 0],
                        [ch + 6, 32 + i, 127],
                        [ch - 10, 32 + i, 0]
                    ]
                );
            }
            let notes = run(&mut b, &[pad, pad | hot, 0]);
            assert_eq!(notes.last(), Some(&[ch - 10, 24, 0]));
            assert_eq!(b.pads[d][0], Some(66));
            assert!(!b.cue_second[d]);
            assert_eq!(b.clear_tx[d], 8);
            run(&mut b, &[shift, shift | hot, 0, shift, shift | hot, 0]);
            assert!(!b.cue_second[d]);
            run(&mut b, &[hot << 1, 0, shift, shift | hot, 0]);
            assert!(!b.stems_mode[d] && b.cue_second[d]);
            b.feedback([ch + 2, 117, 127]);
            assert!(!b.cue_second[d] && !b.cue_profile);
        }
    }
    #[test]
    fn mst_taps_and_both_chord_orders() {
        for d in 0..2 {
            let mut b = Bridge::default();
            let ch = 0x90 + d as u8;
            b.feedback([ch + 2, 117, 127]);
            let sync = 1u128 << (13 + 30 * d);
            let mst = sync << 1;
            assert!(run(&mut b, &[0, sync, sync]).is_empty());
            assert_eq!(run(&mut b, &[0]), [[ch, 13, 127], [ch - 16, 13, 0]]);
            assert_eq!(run(&mut b, &[mst, 0]), [[ch, 14, 127], [ch - 16, 14, 0]]);
            let both = sync | mst;
            for first in [sync, mst, both] {
                for last in [sync, mst, 0] {
                    assert_eq!(
                        run(&mut b, &[first, both, both, last, 0]),
                        [[ch, 15, 127], [ch - 16, 15, 0]]
                    );
                }
            }
            assert_eq!(b.sync_hits[d], 1);
            assert_eq!(b.perf.tempo_hits[d], [1, 9]);
        }
    }
    #[test]
    fn mst_led_follows_djay_and_chords_stay_local() {
        let mut b = Bridge::default();
        b.feedback([0x92, 14, 127]);
        b.feedback([0x93, 14, 0]);
        b.feedback([0x92, 116, 0]);
        assert_eq!([b.frame()[14], b.frame()[44]], [lit(11), 44]);
        let buttons = (1 << 13) | (1 << 44);
        assert_eq!(
            run(&mut b, &[0, buttons, 0]),
            [
                [0x90, 13, 127],
                [0x80, 13, 0],
                [0x91, 14, 127],
                [0x81, 14, 0]
            ]
        );
        b.feedback([0x82, 14, 127]);
        b.feedback([0x93, 14, 127]);
        assert_eq!([b.frame()[14], b.frame()[44]], [44, lit(11)]);
        b.feedback([0x93, 14, 0]);
        assert_eq!([b.frame()[14], b.frame()[44]], [44, 44]);
        b.feedback([0x92, 115, 127]);
        assert_eq!(b.frame()[44], 0);
        assert_eq!(run(&mut b, &[1 << 14, 0, 1 << 13]), [[0x90, 13, 127]]);
        b.feedback([0x92, 117, 127]);
        assert_eq!(run(&mut b, &[0]), [[0x80, 13, 0]]);
    }
    #[test]
    fn mst_ignore_held_at_connect_and_repeated_presses_until_release() {
        let mut b = Bridge::default();
        b.feedback([0x92, 117, 0]);
        let s = 1 << 13;
        let m = 1 << 14;
        assert!(run(&mut b, &[s, s | m, m, 0]).is_empty());
        assert_eq!(
            run(&mut b, &[s, s | m, m, s | m, s, 0]),
            [[0x90, 15, 127], [0x80, 15, 0]]
        );
        assert_eq!(
            run(&mut b, &[m, s, 0]),
            [
                [0x90, 14, 127],
                [0x80, 14, 0],
                [0x90, 13, 127],
                [0x80, 13, 0]
            ]
        );
    }
    fn enabled() -> Bridge {
        let mut b = Bridge::default();
        for status in [0x94, 0x95] {
            for i in 0..8 {
                b.feedback([status, i, 64 + i]);
            }
        }
        b
    }
    #[test]
    fn only_a_prior_local_shift_and_a_populated_pad_can_clear() {
        for d in 0..2 {
            for p in 0..8 {
                let mut b = enabled();
                let pad = 1u128 << (d * 30 + 20 + p);
                let sh = 1u128 << (d * 30 + 12);
                let other = 1u128 << ((1 - d) * 30 + 12);
                let on = 0x96 + d as u8;
                let off = 0x86 + d as u8;
                let n = p as u8;
                assert!(run(&mut b, &[sh, sh | pad, 0, sh | pad, 0]).is_empty());
                assert_eq!(
                    run(&mut b, &[pad, pad | sh, sh, 0, other, other | pad, 0]),
                    [[on, n, 127], [off, n, 0], [on, n, 127], [off, n, 0]]
                );
                assert_eq!(
                    run(&mut b, &[sh, sh | pad, sh | pad, pad, 0]),
                    [[on, n + 8, 127], [off, n + 8, 0]]
                );
                b.feedback([0x94 + d as u8, n, 0]);
                assert!(run(&mut b, &[sh, sh | pad, 0]).is_empty());
                assert_eq!(b.clear_tx[d], 1);
            }
        }
    }
    #[test]
    fn banks_are_local_and_release_the_original_note() {
        let mut b = enabled();
        let pad = 1 << 20;
        let sh = 1 << 12;
        let stem = 1 << 17;
        let cue = 1 << 16;
        let x = run(&mut b, &[0, pad, pad | stem, 0]);
        assert_eq!(x[0], [0x96, 0, 127]);
        assert_eq!(x.last(), Some(&[0x86, 0, 0]));
        assert_eq!(b.stems_mode, [true, false]);
        assert!(run(&mut b, &[sh, sh | pad, 0]).is_empty());
        assert_eq!(
            run(&mut b, &[pad | (1 << 50), 0]),
            [[0x96, 16, 127], [0x97, 0, 127], [0x86, 16, 0], [0x87, 0, 0]]
        );
        let x = run(&mut b, &[pad, pad | cue, 0]);
        assert_eq!(x.last(), Some(&[0x86, 16, 0]));
        assert_eq!(b.clear_tx, [0, 0]);
        assert_eq!(b.stems_mode, [false, false]);
    }
    #[test]
    fn all_stems_and_hidden_cue_updates() {
        let mut b = enabled();
        run(&mut b, &[0, (1 << 17) | (1 << 47), 0]);
        for d in 0..2 {
            let ch = 0x94 + d as u8;
            for p in 0..8 {
                let c = 1u128 << (20 + 30 * d + p);
                let n = 16 + p as u8;
                assert_eq!(
                    run(&mut b, &[c, c, 0]),
                    [[0x96 + d as u8, n, 127], [0x86 + d as u8, n, 0]]
                );
                b.feedback([ch, n, 127]);
                b.feedback([ch, p as u8, 96]);
                assert_eq!(b.frame()[20 + 30 * d + p], lit(STEM_HUES[p % 4]));
            }
        }
        run(&mut b, &[(1 << 16) | (1 << 46), 0]);
        assert_eq!(&b.frame()[20..28], &[72; 8]);
        assert_eq!(&b.frame()[50..58], &[72; 8]);
        assert_eq!(b.stem_tx, [8, 8]);
    }
    #[test]
    fn sync_is_feedback_driven_and_meters_are_isolated() {
        let mut b = enabled();
        let k = (1 << 13) | (1 << 43);
        assert_eq!(
            run(&mut b, &[0, k, k, 0]),
            [
                [0x90, 13, 127],
                [0x91, 13, 127],
                [0x80, 13, 0],
                [0x81, 13, 0]
            ]
        );
        assert_eq!(b.sync_led, [None; 2]);
        b.feedback([0x95, 13, 127]);
        b.feedback([0x94, 13, 0]);
        assert_eq!(b.sync_led, [Some(false), Some(true)]);
        b.osc_live = true;
        b.meters = [9, 2];
        let f = b.frame();
        assert_eq!((f[13], f[43], f[86]), (44, 46, 0));
        b.feedback([0x94, 13, 127]);
        b.feedback([0x95, 13, 0]);
        let reversed = b.frame();
        assert_eq!((reversed[13], reversed[43]), (46, 44));
        for i in 0..f.len() {
            if !matches!(i, 13 | 43) {
                assert_eq!(f[i], reversed[i]);
            }
        }
        assert_eq!(&f[87..98], &[126; 11]);
        assert_eq!(&f[98..], &[0; 7]);
        b.osc_live = false;
        assert_eq!(&b.frame()[87..], &[0; 18]);
    }
    #[test]
    fn earlier_profile_cannot_send_new_commands() {
        let mut b = enabled();
        b.feedback([0x98, 0, 68]);
        assert!(!b.pro_profile && b.rgb_profile);
        assert!(run(
            &mut b,
            &[0, 1 << 17, 1 << 13, 1 << 12, (1 << 12) | (1 << 20), 0]
        )
        .is_empty());
        assert_eq!(b.sync_led, [None; 2]);
        assert_eq!(b.stems_mode, [false; 2]);
    }
}
