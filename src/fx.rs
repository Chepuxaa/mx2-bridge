//! Center Mixer FX bank on MX2. Use djay's per-deck Filter FX actions,
//! completely separate from manual FX, instant FX and the upper units.
use crate::{
    bridge::Bridge,
    eq::value,
    lights::{lit, Image},
};
use std::io;

const LEGACY: [&str; 5] = ["Reverb", "Tape Echo", "Noise", "Flanger", "FILTER"];
const CUSTOM: [&str; 5] = ["Reverb FX", "Gate FX", "Alarm", "Reverb", "FILTER"];
const HUES: [u8; 5] = [1, 7, 11, 5, 3];

#[derive(Default, Clone, PartialEq, Eq)]
pub struct MixerFx {
    pub profile: bool,
    pub custom: bool,
    pub raw: [Option<u16>; 2],
    pub position: [Option<u8>; 2],
    pub selected: [Option<usize>; 2],
    pub enabled: [Option<bool>; 2],
    anchor: [Option<u16>; 2],
    started: [bool; 2],
    pending: Option<usize>,
    consumed: bool,
    pub clicks: [[u64; 6]; 2],
    pub turns: [u64; 2],
    pub rx: [[u64; 3]; 2],
}
impl MixerFx {
    // Fresh HID seed after detach. Keep all djay feedback and the current bank.
    pub(crate) fn reset_input(&mut self) {
        self.anchor = [None; 2];
        self.started = [false; 2];
        self.pending = None;
        self.consumed = false;
    }

    pub fn name(&self, slot: usize) -> &'static str {
        if self.custom {
            CUSTOM[slot]
        } else {
            LEGACY[slot]
        }
    }

    pub(crate) fn disconnect(&mut self) {
        if self.profile {
            self.profile = false;
            self.custom = false;
            self.selected = [None; 2];
            self.enabled = [None; 2];
            self.position = [None; 2];
            self.anchor = self.raw;
            self.started = [false; 2];
            self.pending = None;
            self.consumed = false;
        }
    }
    pub(crate) fn lights(&self, out: &mut Image) {
        if !self.profile {
            return;
        }
        for (i, &hue) in HUES.iter().enumerate() {
            out[68 + i] = if self.pending == Some(i) || self.selected.contains(&Some(i)) {
                lit(hue)
            } else {
                4 * hue
            };
        }
        for d in 0..2 {
            let hue = self.selected[d].map_or(18, |i| HUES[i]);
            out[62 + 4 * d] = match self.enabled[d] {
                Some(true) => lit(hue),
                Some(false) => 4 * hue,
                None => 0,
            };
        }
    }
    pub(crate) fn report(&self) -> String {
        format!("mixer_fx={} custom={} raw={:?} cc={:?} selected={:?} enabled={:?} pending={:?} clicks={:?} turns={:?} rx[select,on,cc]={:?}\n",self.profile,self.custom,self.raw,self.position,self.selected.map(|p|p.map(|i|self.name(i))),self.enabled,self.pending,self.clicks,self.turns,self.rx)
    }
}
impl Bridge {
    pub(crate) fn fx_reply(&mut self, channel: u8, n: u8, v: u8) {
        self.select_profile(channel);
        self.loop_profile = true;
        self.flux_profile = true;
        let f = &mut self.fx;
        f.profile = true;
        let d = usize::from(channel & 1);
        let kind = match n {
            36 => {
                f.position[d] = Some(v);
                2
            }
            40..=44 => {
                let slot = Some(usize::from(n - 40));
                if v > 0 {
                    f.selected[d] = slot;
                } else if f.selected[d] == slot {
                    f.selected[d] = None;
                }
                0
            }
            45 => {
                f.enabled[d] = Some(v > 0);
                1
            }
            _ => return,
        };
        f.rx[d][kind] += 1;
        self.rx += 1;
        self.last_in = format!("{} Mixer FX · {} · {}", ["A", "B"][d], n, v);
    }

    fn fx_action(
        &mut self,
        d: usize,
        slot: Option<usize>,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        // Both button-action and button-toggle are edge triggered. A short
        // Note pair also makes it impossible to leave a latch on profile change.
        let note = slot.map_or(62, |i| 68 + i as u8);
        send([0x94 + d as u8, note, 127])?;
        self.tx += 1;
        send([0x84 + d as u8, note, 0])?;
        self.tx += 1;
        self.fx.clicks[d][slot.unwrap_or(5)] += 1;
        self.last_out = format!(
            "{} Mixer FX · {}",
            ["A", "B"][d],
            slot.map_or("ON/OFF", |i| self.fx.name(i))
        );
        Ok(())
    }

    pub(crate) fn fx_keys(
        &mut self,
        bits: u128,
        old: u128,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        if !self.fx.profile {
            return Ok(());
        }
        let selectors = ((bits >> 68) & 31) as u8;
        let prior = ((old >> 68) & 31) as u8;
        if prior == 0 && selectors.count_ones() == 1 {
            self.fx.pending = Some(selectors.trailing_zeros() as usize);
            self.fx.consumed = false;
        } else if selectors != 0 && selectors != prior {
            // Overlapping selectors cancel the broadcast for the entire chord.
            self.fx.pending = None;
            self.fx.consumed = true;
        }
        for d in 0..2 {
            let on = 1u128 << (62 + 4 * d);
            if bits & !old & on == 0 {
                continue;
            }
            if let Some(slot) = self.fx.pending {
                self.fx.consumed = true;
                self.fx_action(d, Some(slot), &mut send)?;
            } else if selectors == 0 && prior == 0 {
                self.fx_action(d, None, &mut send)?;
            }
        }
        if selectors == 0 && prior != 0 {
            if let Some(slot) = self.fx.pending.take() {
                if !self.fx.consumed {
                    for d in 0..2 {
                        self.fx_action(d, Some(slot), &mut send)?;
                    }
                }
            }
            self.fx.consumed = false;
        }
        Ok(())
    }

    pub(crate) fn fx_input(
        &mut self,
        raw: &[u16; 26],
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for d in 0..2 {
            let v = raw[12 + 5 * d];
            if v > 4095 {
                continue;
            }
            self.fx.raw[d] = Some(v);
            if !self.fx.profile || self.fx.anchor[d].is_none() {
                self.fx.anchor[d] = Some(v);
                continue;
            }
            let old = self.fx.anchor[d].unwrap();
            let first = !self.fx.started[d];
            let next = value(v);
            if value(old) == next || v.abs_diff(old) < if first { 6 } else { 3 } {
                continue;
            }
            // Only establish the initial value on the first actual movement.
            // djay controls pickup using the current position of its filter.
            if first {
                send([0xb4 + d as u8, 36, value(old)])?;
                self.tx += 1;
                self.fx.turns[d] += 1;
                self.fx.started[d] = true;
            }
            send([0xb4 + d as u8, 36, next])?;
            self.tx += 1;
            self.fx.turns[d] += 1;
            self.fx.anchor[d] = Some(v);
            self.last_out = format!("{} Mixer FX · {}", ["A", "B"][d], next);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(b: &mut Bridge, bits: u128) -> Vec<[u8; 3]> {
        let mut out = vec![];
        b.input(bits, |m| {
            out.push(m);
            Ok(())
        })
        .unwrap();
        out
    }
    fn bridge() -> Bridge {
        let mut b = Bridge::default();
        b.feedback([0x92, 109, 127]);
        b.feedback([0x93, 108, 0]);
        assert!(b.fx.profile && b.loop_profile && b.eq_profile && b.flux_profile);
        assert_eq!(b.led, [Some(true), None, None, Some(false)]);
        assert!(run(&mut b, 0).is_empty());
        b
    }
    #[test]
    fn custom_bank_matches_both_decks_and_does_not_change_transport() {
        let mut b = bridge();
        assert!(!b.fx.custom);
        let previous = b.led;
        b.feedback([0x92, 111, 127]);
        b.feedback([0x93, 110, 0]);
        assert!(b.fx.custom && b.fx.profile && b.loop_profile && b.eq_profile);
        assert_eq!(b.led, previous);
        for (i, key) in [
            "FilterFXFilterReverb",
            "FilterFXFilterGate",
            "FilterFXAlarm",
            "FilterFXReverb",
            "FilterFXFilter",
        ]
        .iter()
        .enumerate()
        {
            let xml = include_str!("../MX2 Bridge.djayMidiMapping");
            let pair = format!("<key>actionParameter</key><string>{key}</string>");
            assert_eq!(xml.matches(&pair).count(), 2);
            for d in 0..2 {
                b.feedback([0x92 + d, 40 + i as u8, 127]);
                assert_eq!(b.fx.selected[d as usize], Some(i));
                assert_eq!(b.fx.name(i), CUSTOM[i]);
            }
        }
        b.feedback([0x92, 109, 127]);
        assert!(!b.fx.custom);
        assert_eq!(b.fx.name(1), "Tape Echo");
    }

    #[test]
    fn short_press_only_broadcasts_on_release() {
        let mut b = bridge();
        let original = b.frame();
        for i in 0..5 {
            let mask = 1u128 << (68 + i);
            assert!(run(&mut b, mask).is_empty());
            assert!(run(&mut b, mask).is_empty());
            assert_eq!(b.frame()[68 + i], lit(HUES[i]));
            let n = 68 + i as u8;
            assert_eq!(
                run(&mut b, 0),
                [[0x94, n, 127], [0x84, n, 0], [0x95, n, 127], [0x85, n, 0]]
            );
            assert_eq!(b.frame(), original);
        }
        assert_eq!(b.fx.clicks, [[1, 1, 1, 1, 1, 0]; 2]);
    }
    #[test]
    fn combo_selects_only_the_requested_side_and_suppresses_toggle() {
        let mut b = bridge();
        for d in 0..2 {
            let on = 1u128 << (62 + 4 * d);
            let selector = 1u128 << (68 + d);
            let n = 68 + d as u8;
            assert!(run(&mut b, selector).is_empty());
            assert_eq!(
                run(&mut b, selector | on),
                [[0x94 + d as u8, n, 127], [0x84 + d as u8, n, 0]]
            );
            assert!(run(&mut b, selector | on).is_empty());
            assert!(run(&mut b, if d == 0 { selector } else { on }).is_empty());
            assert!(run(&mut b, 0).is_empty());
            assert_eq!(
                run(&mut b, on),
                [[0x94 + d as u8, 62, 127], [0x84 + d as u8, 62, 0]]
            );
            assert!(run(&mut b, 0).is_empty());
        }
        assert_eq!(b.fx.clicks, [[1, 0, 0, 0, 0, 1], [0, 1, 0, 0, 0, 1]]);
    }
    #[test]
    fn cold_start_overlap_and_profile_change_do_not_trigger_fx() {
        let mut b = Bridge::default();
        let a = 1 << 68;
        let z = 1 << 72;
        b.feedback([0x92, 40, 0]);
        for bits in [a, 0, a, a | z, z, 0, a] {
            assert!(run(&mut b, bits).is_empty());
        }
        b.feedback([0x92, 101, 127]);
        assert!(!b.fx.profile && b.loop_profile);
        for bits in [0, z, 0, 1 << 66, 0] {
            assert!(run(&mut b, bits).is_empty());
        }
        assert_eq!(&b.frame()[68..73], &[0; 5]);
        b.feedback([0x93, 109, 0]);
        b.feedback([0x92, 45, 127]);
        b.feedback([0x94, 13, 127]);
        assert!(!b.fx.profile);
        assert_eq!(b.fx.enabled, [None; 2]);
    }
    #[test]
    fn lighting_follows_independent_returns_and_release_order() {
        let mut b = bridge();
        let start = b.frame();
        b.feedback([0x92, 44, 127]);
        b.feedback([0x92, 41, 127]);
        b.feedback([0x82, 44, 127]);
        b.feedback([0x93, 42, 127]);
        b.feedback([0x92, 45, 127]);
        b.feedback([0x93, 45, 0]);
        assert_eq!(b.fx.selected, [Some(1), Some(2)]);
        let mut expected = start;
        expected[62] = lit(7);
        expected[66] = 44;
        expected[69] = lit(7);
        expected[70] = lit(11);
        assert_eq!(b.frame(), expected);
        b.feedback([0x93, 42, 0]);
        assert_eq!(b.fx.selected, [Some(1), None]);
        assert_eq!(b.fx.enabled, [Some(true), Some(false)]);
    }
    #[test]
    fn both_filter_pots_are_silent_at_seed_then_send_center_and_extremes() {
        let mut b = Bridge::default();
        let mut raw = [2047; 26];
        b.feedback([0x92, 101, 127]);
        b.analog(&raw, |_| panic!()).unwrap();
        for side in 0..2 {
            b.feedback([0xb2 + side, 36, 64]);
            let mut out = vec![];
            for x in [2047, 2048, 0, 0, 2047, 4095, 65535, 2047] {
                raw[12 + side as usize * 5] = x;
                b.analog(&raw, |m| {
                    out.push(m);
                    Ok(())
                })
                .unwrap();
            }
            assert_eq!(out, [64, 0, 64, 127, 64].map(|n| [0xb4 + side, 36, n]));
        }
        assert_eq!(b.fx.position, [Some(64); 2]);
        assert_eq!(b.fx.turns, [5; 2]);
        assert_eq!(b.knob_tx, [[0; 4]; 2]);
        assert_eq!(b.slider_tx, [0; 5]);
    }
}
