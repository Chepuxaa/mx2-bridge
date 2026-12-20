//! Five independent sliders and two banks of eight Hot Cues.
//! Physical positions are sampled even while an older mapping is selected.
use crate::{
    bridge::Bridge,
    lights::{lit, Image, RAINBOW, WHITE},
};
use std::io;

const LABELS: [&str; 5] = ["A VOLUME", "B VOLUME", "CROSS", "A TEMPO", "B TEMPO"];

fn encode(i: usize, raw: u16) -> [u8; 3] {
    let v = u32::from(raw.min(4095));
    if i < 3 {
        let value = if i == 2 && (2032..=2063).contains(&v) {
            64
        } else {
            ((v * 127 + 2047) / 4095) as u8
        };
        return [[0xb4, 0xb5, 0xbf][i], 40, value];
    }
    // Both MX2 tempo rails run opposite to the djay slider. Mirror only
    // their 12-bit positions, including the first pickup sample.
    let v = 4095 - v;
    // djay speed takes a 14-bit pitch wheel. Keep the centre exactly at
    // 8192, LSB first. A small neutral band allows for mechanical tolerance.
    let x = if (2042..=2053).contains(&v) {
        8192
    } else if v < 2048 {
        v * 4
    } else {
        8192 + ((v - 2048) * 8191 + 1023) / 2047
    };
    [0xe0 + (i - 3) as u8, (x & 127) as u8, (x >> 7) as u8]
}
fn pad_msg(d: usize, p: usize, on: bool) -> [u8; 3] {
    [
        (if on { 0x96 } else { 0x86 }) + d as u8,
        p as u8,
        if on { 127 } else { 0 },
    ]
}

impl Bridge {
    pub(crate) fn set_cue_bank(&mut self, d: usize, second: bool) {
        if self.cue_second[d] != second {
            std::mem::swap(&mut self.pads[d], &mut self.other_pads[d]);
            self.cue_second[d] = second;
            self.shift_ready[d] = false;
        }
    }
    pub(crate) fn reset_cue_banks(&mut self) {
        self.reset_sampler();
        for d in 0..2 {
            self.set_cue_bank(d, false);
        }
        self.cue_profile = false;
        self.other_pads = [[None; 8]; 2];
        self.cue_page_reply = [None; 2];
    }
    pub(crate) fn select_profile(&mut self, channel: u8) {
        let eq = matches!(channel, 2 | 3);
        if eq != self.eq_profile {
            if !eq {
                self.clear_flux_profile();
                self.reset_master();
            }
            self.eq_profile = eq;
            self.knob_anchor = self.knobs;
            self.knob_started = [[false; 4]; 2];
            self.knob_feedback = [[None; 4]; 2];
        }
        let pro = eq || matches!(channel, 4 | 5);
        let rgb = pro || matches!(channel, 8 | 9);
        self.jog_profile = rgb || channel >= 12;
        let mix = rgb || channel >= 14;
        if mix != self.mix_profile || rgb != self.rgb_profile || pro != self.pro_profile {
            if !eq {
                self.reset_cue_banks();
            }
            self.pro_profile = pro;
            self.stems_mode = [false; 2];
            self.stems = [[None; 8]; 2];
            self.sync_led = [None; 2];
            self.shift_ready = [false; 2];
            self.rgb_profile = rgb;
            self.mix_profile = mix;
            self.pads = [[None; 8]; 2];
            self.anchor = self.sliders;
            self.picked = [false; 5];
        }
    }

    pub fn analog(
        &mut self,
        raw: &[u16; 26],
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.eq_input(raw, &mut send)?;
        self.fx_input(raw, &mut send)?;
        self.performance_input(raw, &mut send)?;
        for (i, &v) in raw[21..26].iter().enumerate() {
            if v > 4095 {
                continue;
            }
            self.sliders[i] = Some(v);
            if !self.mix_profile || self.anchor[i].is_none() {
                self.anchor[i] = Some(v);
                continue;
            }
            let old = self.anchor[i].unwrap();
            let start = encode(i, old);
            let next = encode(i, v);
            let threshold = if self.picked[i] { 2 } else { 6 };
            let stop = self.picked[i] && matches!(v, 0 | 2047 | 2048 | 4095);
            if start == next || (v.abs_diff(old) < threshold && !stop) {
                continue;
            }
            // On the first real movement, give djay Pickup Mode the starting
            // position too. This covers quick crossings and end stops.
            if !self.picked[i] {
                send(start)?;
                self.slider_tx[i] += 1;
                self.tx += 1;
                self.picked[i] = true;
            }
            send(next)?;
            self.slider_tx[i] += 1;
            self.tx += 1;
            self.anchor[i] = Some(v);
            self.last_out = format!("{}   ·   {:.1} %", LABELS[i], f32::from(v) * 100. / 4095.);
        }
        Ok(())
    }

    // End the old interval before starting another. A later physical release
    // of the old pad must not stop the new roll or fire a cue.
    pub(crate) fn stop_roll(
        &mut self,
        d: usize,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for p in 0..8 {
            if let Some(n @ 48..=55) = self.pad_note[d][p] {
                send(pad_msg(d, n as usize, false))?;
                self.tx += 1;
                self.pad_note[d][p] = None;
                self.pad_down[d][p] = false;
            }
        }
        Ok(())
    }
    pub(crate) fn pad_input(
        &mut self,
        bits: u128,
        old: u128,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for d in 0..2 {
            let bank = 20 + 30 * d;
            let edges = (((bits ^ old) >> bank) & 255) as u8;
            if edges == 0 {
                continue;
            }
            for p in 0..8 {
                if edges & (1 << p) == 0 {
                    continue;
                }
                let on = bits & (1u128 << (bank + p)) != 0;
                if on == self.pad_down[d][p] {
                    continue;
                }
                let note = if on {
                    let Some(n) = self.press_note(d, p, bits, old) else {
                        continue;
                    };
                    n
                } else {
                    let Some(n) = self.pad_note[d][p] else {
                        continue;
                    };
                    n
                };
                if on && (48..=55).contains(&note) {
                    self.stop_roll(d, &mut send)?;
                }
                send(pad_msg(d, note as usize, on))?;
                self.pad_note[d][p] = on.then_some(note);
                self.pad_down[d][p] = on;
                self.tx += 1;
                if on {
                    self.pad_hits[d] |= 1 << p;
                    match note {
                        8..=15 | 32..=39 => self.clear_tx[d] += 1,
                        16..=23 => self.stem_tx[d] += 1,
                        40..=47 => self.sample_hits[d] += 1,
                        48..=55 => self.roll_hits[d] += 1,
                        _ => {}
                    }
                }
                self.last_out = format!(
                    "{} {} {}   ·   {}",
                    ["A", "B"][d],
                    match note {
                        8..=15 | 32..=39 => "CLEAR",
                        16..=19 => "MUTE",
                        20..=23 => "SOLO",
                        40..=47 => "SAMPLE",
                        48..=55 => "ROLL",
                        _ => "HOT CUE",
                    },
                    if (48..=55).contains(&note) {
                        crate::pro::ROLL_LENGTHS[p].to_owned()
                    } else {
                        (p + 1 + if (24..40).contains(&note) { 8 } else { 0 }).to_string()
                    },
                    if on { "нажат" } else { "отпущен" }
                );
            }
        }
        Ok(())
    }
    pub fn release_pads(
        &mut self,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for d in 0..2 {
            for p in 0..8 {
                if let Some(note) = self.pad_note[d][p] {
                    send(pad_msg(d, note as usize, false))?;
                    self.tx += 1;
                    self.pad_down[d][p] = false;
                    self.pad_note[d][p] = None;
                }
            }
        }
        Ok(())
    }
    pub(crate) fn pad_feedback(&mut self, d: usize, p: usize, v: u8) {
        if self.cue_second[d] == (p >= 8) {
            self.pads[d][p % 8] = Some(v);
        } else {
            self.other_pads[d][p % 8] = Some(v);
        }
        self.pad_rx[d] += 1;
        self.rx += 1;
        self.last_in = format!("{} HOT CUE {}   ·   {}", ["A", "B"][d], p + 1, v);
    }
    pub(crate) fn pad_lights(&self, image: &mut Image) {
        if !self.mix_profile {
            return;
        }
        for d in 0..2 {
            let base = 30 * d;
            image[base + 16] = lit(if self.cue_second[d] { 14 } else { 11 });
            for (p, &hue) in RAINBOW.iter().enumerate() {
                let pressed = self.cue_held(d, p);
                image[base + 20 + p] = if let Some(color) = self.swatch(d, p) {
                    color.led(pressed)
                } else if self.rgb_profile && self.pads[d][p].unwrap_or(0) != 0 {
                    if pressed {
                        lit(hue)
                    } else {
                        hue * 4
                    }
                } else if pressed {
                    lit(WHITE)
                } else {
                    match self.pads[d][p] {
                        None | Some(0) => 0,
                        Some(127) => lit(hue),
                        _ => hue * 4 + 1,
                    }
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(v: [u16; 5]) -> [u16; 26] {
        let mut a = [0u16; 26];
        a[21..].copy_from_slice(&v);
        a
    }

    #[test]
    fn slider_endpoints_centers_resolution_and_monotonicity() {
        for i in 0..5 {
            let status = [0xb4, 0xb5, 0xbf, 0xe0, 0xe1][i];
            let decoded = |v| {
                let [s, a, b] = encode(i, v);
                assert_eq!(s, status);
                assert!(a < 128 && b < 128);
                if i < 3 {
                    assert_eq!(a, 40);
                    u16::from(b)
                } else {
                    u16::from(b) * 128 + u16::from(a)
                }
            };
            assert_eq!(decoded(0), if i < 3 { 0 } else { 16383 });
            assert_eq!(decoded(4095), if i < 3 { 127 } else { 0 });
            assert_eq!(decoded(2048), if i < 3 { 64 } else { 8192 });
            if i >= 2 {
                assert_eq!(decoded(2047), decoded(2048));
            }
            let mut count = 1;
            for v in 1..=4095 {
                let (prev, next) = (decoded(v - 1), decoded(v));
                assert!(if i < 3 { next >= prev } else { next <= prev });
                if next != prev {
                    count += 1;
                }
            }
            assert!(if i < 3 { count == 128 } else { count > 4000 });
        }
    }
    #[test]
    fn both_tempo_pickups_follow_the_new_orientation() {
        let mut b = Bridge::default();
        b.feedback([0x9f, 28, 0]);
        let mut data = vec![];
        for value in [0, 2047, 2048, 4095] {
            b.analog(&levels([1000, 2000, 3000, value, value]), |m| {
                data.push(m);
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(
            data,
            [
                [0xe0, 127, 127],
                [0xe0, 0, 64],
                [0xe1, 127, 127],
                [0xe1, 0, 64],
                [0xe0, 0, 0],
                [0xe1, 0, 0]
            ]
        );
    }
    #[test]
    fn silent_seed_outliers_old_profiles_and_small_noise() {
        let mut b = Bridge::default();
        let mut none = |_| panic!("no MIDI expected");
        b.feedback([0x9c, 29, 127]);
        b.analog(&levels([300; 5]), &mut none).unwrap();
        b.analog(&levels([1500; 5]), &mut none).unwrap();
        b.input(0, &mut none).unwrap();
        b.input(1 << 20, &mut none).unwrap();
        b.feedback([0x9e, 29, 127]);
        b.input(0, &mut none).unwrap();
        let mut a = levels([1500; 5]);
        a[0..21].fill(4095);
        b.analog(&a, &mut none).unwrap();
        for val in [1503, 1498, 1501, 1500, 65535] {
            b.analog(&levels([val; 5]), &mut none).unwrap();
        }
        assert_eq!(b.tx, 0);
        assert_eq!(b.sliders, [Some(1500); 5]);
        assert!(b.mix_profile && b.jog_profile);
    }
    #[test]
    fn each_fader_has_its_own_first_movement_and_pickup() {
        let mut b = Bridge::default();
        b.feedback([0x9f, 28, 0]);
        let mut a = levels([4095; 5]);
        b.analog(&a, |_| panic!()).unwrap();
        for i in 0..5 {
            let mut data = vec![];
            for value in [2048, 2048, 0] {
                a[21 + i] = value;
                b.analog(&a, |m| {
                    data.push(m);
                    Ok(())
                })
                .unwrap();
            }
            assert_eq!(data, [encode(i, 4095), encode(i, 2048), encode(i, 0)]);
        }
        assert_eq!(b.slider_tx, [3; 5]);
        b.feedback([0x9c, 28, 0]);
        b.analog(&levels([4095; 5]), |_| panic!()).unwrap();
        assert!(!b.mix_profile && b.jog_profile);
    }
    #[test]
    fn every_pad_releases_once_even_when_shift_changes() {
        let mut b = Bridge::default();
        b.feedback([0x9e, 0, 20]);
        b.input(0, |_| panic!()).unwrap();
        for d in 0..2 {
            for p in 0..8 {
                let key = 1u128 << (20 + 30 * d + p);
                let shift = 1u128 << (12 + 30 * d);
                let mut out = vec![];
                for bits in [key, key, key | shift, shift, shift | key, key, 0] {
                    b.input(bits, |m| {
                        out.push(m);
                        Ok(())
                    })
                    .unwrap();
                }
                assert_eq!(out, [pad_msg(d, p, true), pad_msg(d, p, false)]);
            }
        }
        assert_eq!(b.pad_hits, [255, 255]);
        assert_eq!(b.tx, 32);
    }
    #[test]
    fn feedback_is_independent_from_touch_and_deck() {
        let mut b = Bridge::default();
        b.feedback([0x96, 0, 127]); // do not treat an input echo as feedback
        assert!(!b.mix_profile);
        b.feedback([0x9f, 7, 20]);
        b.feedback([0x9e, 0, 127]);
        assert_eq!(b.frame()[20], lit(RAINBOW[0]));
        assert_eq!(b.frame()[57], 4 * RAINBOW[7] + 1);
        assert_eq!(b.frame()[50], 0);
        b.input(0, |_| panic!()).unwrap();
        b.input((1 << 57) | (1 << 20), |_| Ok(())).unwrap();
        assert_eq!(b.frame()[57], lit(WHITE));
        b.feedback([0x8f, 7, 64]);
        b.feedback([0x9e, 0, 20]);
        b.input(0, |_| Ok(())).unwrap();
        assert_eq!(b.frame()[57], 0);
        assert_eq!(b.frame()[20], 4 * RAINBOW[0] + 1);
        b.feedback([0x9e, 0, 0]);
        assert_eq!(b.frame()[20], 0);
        b.feedback([0x9a, 29, 127]);
        assert!(!b.mix_profile && !b.jog_profile);
        assert_eq!(b.pads, [[None; 8]; 2]);
    }
    #[test]
    fn startup_holds_do_not_trigger_and_exit_sends_releases() {
        let mut b = Bridge::default();
        b.feedback([0x9e, 29, 0]);
        let bits = (1 << 24) | (1 << 52);
        b.input(bits, |_| panic!()).unwrap();
        b.input(0, |_| panic!()).unwrap();
        b.input(bits, |_| Ok(())).unwrap();
        let mut data = vec![];
        b.release_pads(|m| {
            data.push(m);
            Ok(())
        })
        .unwrap();
        b.release_pads(|_| panic!()).unwrap();
        assert_eq!(data, [[0x86, 4, 0], [0x87, 2, 0]]);
        assert_eq!(b.pad_down, [[false; 8]; 2]);
    }
}
