//! Traktor MX2 input reports. Byte offsets include the report ID.
//! Labels are in wire order. A and B refer to the physical left and right sides.

use std::convert::TryInto;

#[rustfmt::skip]
pub const BUTTONS: [&str; 82] = [
    "A FX 1", "A FX 2", "A FX 3", "A FX 4",
    "A FAV", "A PREP", "A PREVIEW", "A VIEW",
    "A FLUX", "A REV", "A TT", "A JOG", "A SHIFT", "A SYNC", "A MASTER", "A KEY",
    "A HOTCUES", "A STEMS", "A PATTERN", "A FLUX LOOP",
    "A PAD 1", "A PAD 2", "A PAD 3", "A PAD 4",
    "A PAD 5", "A PAD 6", "A PAD 7", "A PAD 8", "A CUE", "A PLAY",
    "B FX 1", "B FX 2", "B FX 3", "B FX 4",
    "B FAV", "B PREP", "B PREVIEW", "B VIEW",
    "B FLUX", "B REV", "B TT", "B JOG", "B SHIFT", "B SYNC", "B MASTER", "B KEY",
    "B HOTCUES", "B STEMS", "B PATTERN", "B FLUX LOOP",
    "B PAD 1", "B PAD 2", "B PAD 3", "B PAD 4",
    "B PAD 5", "B PAD 6", "B PAD 7", "B PAD 8", "B CUE", "B PLAY",
    "A FX ASSIGN 1", "A FX ASSIGN 2", "A MIXER FX ON", "A HP CUE",
    "B FX ASSIGN 1", "B FX ASSIGN 2", "B MIXER FX ON", "B HP CUE",
    "MIXER FX 1", "MIXER FX 2", "MIXER FX 3", "MIXER FX 4", "FILTER", "MIC",
    "A BROWSE PUSH", "A MOVE PUSH", "A SIZE PUSH",
    "B BROWSE PUSH", "B MOVE PUSH", "B SIZE PUSH",
    "A JOG TOUCH", "B JOG TOUCH",
];

#[rustfmt::skip]
pub const ANALOGS: [&str; 26] = [
    "A FX KNOB 1", "A FX KNOB 2", "A FX KNOB 3", "A FX KNOB 4",
    "B FX KNOB 1", "B FX KNOB 2", "B FX KNOB 3", "B FX KNOB 4",
    "A GAIN", "A HIGH", "A MID", "A LOW", "A MIXER FX",
    "B GAIN", "B HIGH", "B MID", "B LOW", "B MIXER FX",
    "MAIN", "CUE MIX", "CUE VOL", "A FADER", "B FADER", "CROSSFADER",
    "A TEMPO", "B TEMPO",
];

#[rustfmt::skip]
pub const ENCODERS: [&str; 6] = [
    "A BROWSE", "A MOVE", "A SIZE", "B BROWSE", "B MOVE", "B SIZE",
];

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Report {
    Buttons { bits: u128, encoders: [u8; 6] },
    Analog([u16; 26]),
    Jogs([u32; 2]),
}

/// Windows may pad all reports to 53 bytes. Read only the defined prefix.
/// Keep analog words intact so a diagnostic can detect values outside 0..=4095.
pub fn parse(b: &[u8]) -> Option<Report> {
    match *b.first()? {
        1 => {
            let packed = b.get(12..15)?;
            let mut keys = [0; 16];
            keys[..11].copy_from_slice(&b[1..12]);
            // The six high bits of the final byte have no assigned controls.
            let bits = u128::from_le_bytes(keys) & ((1u128 << BUTTONS.len()) - 1);
            let encoders = std::array::from_fn(|i| (packed[i / 2] >> (4 * (i % 2))) & 15);
            Some(Report::Buttons { bits, encoders })
        }
        2 => {
            let words = b.get(1..53)?;
            Some(Report::Analog(std::array::from_fn(|i| {
                u16::from_le_bytes([words[2 * i], words[2 * i + 1]])
            })))
        }
        3 => {
            // Each wheel has one timestamp followed by one position counter.
            let left = b.get(8..12)?.try_into().ok()?;
            let right = b.get(16..20)?.try_into().ok()?;
            Some(Report::Jogs([
                u32::from_le_bytes(left),
                u32::from_le_bytes(right),
            ]))
        }
        _ => None,
    }
}

// Keep the sign of the measured difference at exactly half a revolution.
fn shortest_step(diff: i32, period: i32) -> i32 {
    let step = diff % period;
    if step > period / 2 {
        step - period
    } else if step < -(period / 2) {
        step + period
    } else {
        step
    }
}

pub fn jog_delta(now: u32, old: u32) -> i32 {
    shortest_step(now.wrapping_sub(old) as i32, 960)
}

pub fn encoder_delta(now: u8, old: u8) -> i32 {
    shortest_step(i32::from(now) - i32::from(old), 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_both_decks_and_encoder_nibbles() {
        let mut b = [0; 53];
        b[0] = 1;
        b[4] = 0x20; // A PLAY, bit 29
        b[8] = 0x08; // B PLAY, bit 59
        b[11] = 0xff; // Both jog touches plus unassigned bits
        b[12..15].copy_from_slice(&[0x21, 0x43, 0xf0]);
        b[15..].fill(0xff);
        let expected = Report::Buttons {
            bits: (1 << 29) | (1 << 59) | (3 << 80),
            encoders: [1, 2, 3, 4, 0, 15],
        };
        assert_eq!(parse(&b[..15]), Some(expected));
        assert_eq!(parse(&b), Some(expected));
        assert_eq!((BUTTONS[29], BUTTONS[59]), ("A PLAY", "B PLAY"));
        assert_eq!(ENCODERS[5], "B SIZE");
    }

    #[test]
    fn analog_little_endian_and_last_faders() {
        let mut b = [0; 53];
        b[0] = 2;
        b[1..3].copy_from_slice(&[0x34, 0x02]);
        b[47..].copy_from_slice(&[0x00, 0x08, 0x01, 0x00, 0xff, 0x0f]);
        let mut values = [0; 26];
        values[0] = 0x234;
        values[23..].copy_from_slice(&[2048, 1, 4095]);
        assert_eq!(parse(&b), Some(Report::Analog(values)));
        assert_eq!(ANALOGS[23], "CROSSFADER");
    }

    #[test]
    fn timestamps_and_padding_do_not_affect_jogs() {
        let mut b = [0xaa; 53];
        b[0] = 3;
        b[8..12].copy_from_slice(&[0x34, 0x12, 0xcd, 0xab]);
        b[16..20].copy_from_slice(&[0xbf, 3, 0, 0]);
        let expected = Report::Jogs([0xabcd1234, 959]);
        assert_eq!(parse(&b[..20]), Some(expected));
        assert_eq!(parse(&b), Some(expected));
    }

    #[test]
    fn unknown_and_truncated_reports_are_ignored() {
        assert_eq!(parse(&[0xff; 53]), None);
        for (id, len) in [(1, 15), (2, 53), (3, 20)] {
            let mut b = [0; 53];
            b[0] = id;
            for n in 0..len {
                assert_eq!(parse(&b[..n]), None);
            }
        }
    }

    #[test]
    fn signed_movement_across_wraps() {
        assert_eq!(jog_delta(0, 959), 1);
        assert_eq!(jog_delta(959, 0), -1);
        assert_eq!(jog_delta(1, u32::MAX), 2);
        assert_eq!(jog_delta(u32::MAX, 1), -2);
        assert_eq!(jog_delta(0, 480), -480);
        assert_eq!(jog_delta(480, 0), 480);
        for old in 0u8..16 {
            for step in -7i32..=7 {
                let now = (i32::from(old) + step).rem_euclid(16) as u8;
                assert_eq!(encoder_delta(now, old), step);
            }
        }
    }
}
