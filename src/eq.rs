//! Dedicated, absolute mixer knobs. djay handles pickup and the EQ curve.
//! The fixed EQ targets stay on frequencies when djay displays Neural Mix.
use crate::bridge::Bridge;
use std::io;

pub const CC: [u8; 4] = [32, 52, 53, 54];
const NAMES: [&str; 4] = ["GAIN", "HIGH", "MID", "LOW"];

// The MX2 rests at 2047 at the centre detent. Reserve 2032..=2063 for
// MIDI 64 and retain all 128 steps, including the two adjacent to centre.
pub(crate) fn value(raw: u16) -> u8 {
    match raw {
        0..=2031 => ((u32::from(raw) * 64) / 2032) as u8,
        2032..=2063 => 64,
        _ => 65 + (((u32::from(raw.min(4095)) - 2064) * 63) / 2032) as u8,
    }
}

impl Bridge {
    pub(crate) fn eq_reply(&mut self, channel: u8, cc: u8, v: u8) {
        let Some(k) = CC.iter().position(|&n| n == cc) else {
            return;
        };
        let d = (channel & 1) as usize;
        self.select_profile(channel);
        self.knob_feedback[d][k] = Some(v);
        self.knob_rx[d][k] += 1;
        self.rx += 1;
        self.last_in = format!("{} {}   ·   {}", ["A", "B"][d], NAMES[k], v);
    }

    pub(crate) fn eq_input(
        &mut self,
        raw: &[u16; 26],
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for d in 0..2 {
            for (k, &cc) in CC.iter().enumerate() {
                let v = raw[8 + 5 * d + k];
                if v > 4095 {
                    continue;
                }
                self.knobs[d][k] = Some(v);
                let anchor = &mut self.knob_anchor[d][k];
                if !self.eq_profile || anchor.is_none() {
                    *anchor = Some(v);
                    continue;
                }
                let old = anchor.unwrap();
                let next = value(v);
                let first = !self.knob_started[d][k];
                let threshold = if first { 6 } else { 3 };
                if next == value(old) || v.abs_diff(old) < threshold {
                    continue;
                }
                // Send the initial position only after this knob actually turns.
                // This lets djay detect crossings even on the first movement.
                let mut emit = |n| -> io::Result<()> {
                    send([0xb4 + d as u8, cc, n])?;
                    self.tx += 1;
                    self.knob_tx[d][k] += 1;
                    Ok(())
                };
                if first {
                    emit(value(old))?;
                    self.knob_started[d][k] = true;
                }
                emit(next)?;
                *anchor = Some(v);
                self.last_out = format!("{} {}   ·   {}", ["A", "B"][d], NAMES[k], next);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn center_endpoints_and_entire_cc_range() {
        assert_eq!(
            [0, 2031, 2032, 2047, 2048, 2063, 2064, 4095].map(value),
            [0, 63, 64, 64, 64, 64, 65, 127]
        );
        for x in 1..=4095 {
            assert!((value(x - 1)..=value(x - 1) + 1).contains(&value(x)));
        }
    }
    #[test]
    fn all_eight_controls_are_independent_with_no_startup_commands() {
        let mut b = Bridge::default();
        let mut a = [2047; 26];
        b.feedback([0x92, 29, 127]);
        assert!(b.eq_profile && b.pro_profile && b.mix_profile && b.rgb_profile && b.jog_profile);
        b.analog(&a, |_| panic!()).unwrap();
        for d in 0..2 {
            for k in 0..4 {
                let mut sent = vec![];
                for n in [2047, 2049, 2047, 0, 0, 2047, 4095, 65535, 2047] {
                    a[8 + 5 * d + k] = n;
                    b.analog(&a, |m| {
                        sent.push(m);
                        Ok(())
                    })
                    .unwrap();
                }
                assert_eq!(
                    sent,
                    [64, 0, 64, 127, 64].map(|n| [0xb4 + d as u8, [32, 52, 53, 54][k], n])
                );
            }
        }
        assert_eq!(b.knob_tx, [[5; 4]; 2]);
        assert_eq!(b.slider_tx, [0; 5]);
        assert_eq!(b.knobs, [[Some(2047); 4]; 2]);
        assert_eq!(b.tx, 40);
    }
    #[test]
    fn old_mappings_noise_and_other_knobs_are_silent() {
        let mut b = Bridge::default();
        for status in [0x9a, 0x9c, 0x9e, 0x98, 0x94] {
            b.feedback([status, 29, 127]);
            for n in [0, 4095, 2031] {
                b.analog(&[n; 26], |msg| {
                    assert!(!CC.contains(&msg[1]) || msg[0] >= 0xe0);
                    Ok(())
                })
                .unwrap();
            }
            assert!(!b.eq_profile);
        }
        let mut a = [2031; 26];
        b.feedback([0x93, 29, 127]);
        a[..21].fill(2034);
        for i in [0, 1, 2, 3, 4, 5, 6, 7, 12, 17, 18, 19, 20] {
            a[i] = 4095;
        }
        b.analog(&a, |_| panic!()).unwrap();
        assert_eq!(b.knob_tx, [[0; 4]; 2]);
    }
    #[test]
    fn feedback_never_echoes_and_keeps_stems_and_sync() {
        let mut b = Bridge::default();
        b.feedback([0xb4, 32, 127]);
        b.feedback([0xb2, 40, 0]);
        b.feedback([0xb2, 52, 128]);
        assert!(!b.eq_profile);
        b.feedback([0x94, 13, 127]);
        b.stems_mode[0] = true;
        for d in 0..2 {
            for (k, &cc) in CC.iter().enumerate() {
                b.feedback([0xb2 + d as u8, cc, cc + 1]);
                assert_eq!(b.knob_feedback[d][k], Some(cc + 1));
            }
        }
        assert!(b.eq_profile && b.stems_mode[0]);
        assert_eq!(b.sync_led[0], Some(true));
        assert_eq!(b.tx, 0);
        b.feedback([0x95, 28, 0]);
        assert!(!b.eq_profile && b.pro_profile);
        assert_eq!(b.knob_feedback, [[None; 4]; 2]);
    }
    #[test]
    fn yellow_stems_and_blue_sync_on_both_decks() {
        let mut b = Bridge::default();
        b.feedback([0x92, 13, 127]);
        b.feedback([0x93, 13, 0]);
        for side in 0..2 {
            b.stems_mode = [side == 0, side == 1];
            let f = b.frame();
            assert_eq!(f[17 + 30 * side], 22);
            assert_eq!(f[17 + 30 * (1 - side)], 20);
            assert_eq!((f[13], f[43]), (46, 44));
            assert_eq!(&f[20 + 30 * side..24 + 30 * side], &[56, 36, 28, 4]);
        }
    }
}
