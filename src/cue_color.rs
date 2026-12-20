//! Return codes are defined in the RGB profile's userInfo. Colours follow
//! djay's swatch order. The MX2 accepts palette IDs, not raw RGB triples.
//! See https://github.com/Jean-Ceyrien/mx2-companion/blob/main/source/distribution/docs/HOT-CUE-COLORS.md
use crate::bridge::Bridge;

const PALETTE: [(u32, u8); 17] = [
    (0xeb163a, 1),
    (0xf27900, 3),
    (0x007eff, 11),
    (0xf2b600, 4),
    (0x22c715, 7),
    (0xd12ab5, 15),
    (0x00ccca, 9),
    (0x6a4dff, 12),
    (0x33aaff, 10),
    (0x884dff, 14),
    (0x00e586, 8),
    (0x00def2, 9),
    (0xffdd00, 5),
    (0xf25100, 2),
    (0xff3377, 1),
    (0xf73ed8, 16),
    (0xffffff, 18),
];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Swatch {
    pub rgb: u32,
    pub hue: u8,
}
impl Swatch {
    pub fn from_midi(value: u8) -> Option<Self> {
        // djay sends two intensities per colour. Only physical pressure
        // controls brightness on the MX2, including during feedback changes.
        let index = match value {
            64..=95 => (value - 64) % 16,
            96 | 97 => 16,
            _ => return None,
        };
        let (rgb, hue) = PALETTE[index as usize];
        Some(Self { rgb, hue })
    }
    pub fn led(self, pressed: bool) -> u8 {
        if pressed {
            crate::lights::lit(self.hue)
        } else {
            self.hue * 4
        }
    }
}
impl Bridge {
    pub fn cue_held(&self, d: usize, p: usize) -> bool {
        // A pad held across a bank change still belongs to the old note.
        self.pad_note[d][p] == Some(p as u8 + if self.cue_second[d] { 24 } else { 0 })
    }
    pub fn swatch(&self, deck: usize, pad: usize) -> Option<Swatch> {
        if !self.rgb_profile {
            return None;
        }
        Swatch::from_midi(self.pads[deck][pad]?)
    }

    pub fn colors(&self) -> [usize; 2] {
        std::array::from_fn(|deck| {
            (0..8)
                .filter(|&pad| self.swatch(deck, pad).is_some())
                .count()
        })
    }
    pub fn fallback_colors(&self) -> bool {
        self.rgb_profile
            && self
                .pads
                .iter()
                .flatten()
                .flatten()
                .any(|&v| v != 0 && Swatch::from_midi(v).is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swatches_cover_two_banks_and_white() {
        for v in 0..=127 {
            let code = Swatch::from_midi(v);
            assert_eq!(code.is_some(), (64..=97).contains(&v));
            if let Some(s) = code {
                assert!(s.led(false) < 128 && s.led(true) < 128);
                assert_eq!(s.led(true) / 4, s.hue);
                assert_eq!(s.led(false), s.hue * 4);
                assert_eq!(s.led(true), s.hue * 4 + 2);
            }
        }
        for i in 0..16 {
            let a = Swatch::from_midi(64 + i).unwrap();
            let b = Swatch::from_midi(80 + i).unwrap();
            assert_eq!((a.hue, a.rgb), (b.hue, b.rgb));
            assert_eq!(a, b);
        }
        assert_eq!(Swatch::from_midi(96).unwrap().led(false), 72);
        assert_eq!(Swatch::from_midi(97).unwrap().led(false), 72);
    }
    #[test]
    fn live_recolor_release_and_empty() {
        let mut b = Bridge::default();
        b.input(0, |_| panic!()).unwrap();
        b.feedback([0x98, 0, 64]);
        b.feedback([0x99, 0, 66]);
        assert!(b.rgb_profile && b.mix_profile && b.jog_profile);
        assert_eq!(b.colors(), [1, 1]);
        assert_eq!(b.frame()[20], 4);
        assert_eq!(b.frame()[50], 44);
        assert_eq!(b.swatch(0, 0).unwrap().rgb, 0xeb163a);
        b.input(1 << 20, |m| {
            assert_eq!(m, [0x96, 0, 127]);
            Ok(())
        })
        .unwrap();
        assert_eq!(b.frame()[20], 6);
        b.feedback([0x98, 0, 68]);
        assert_eq!(b.frame()[20], 30);
        b.input(0, |m| {
            assert_eq!(m, [0x86, 0, 0]);
            Ok(())
        })
        .unwrap();
        assert_eq!(b.frame()[20], 28);
        assert_eq!(b.swatch(0, 0).unwrap().rgb, 0x22c715);
        assert_eq!(b.frame()[50], 44);
        b.feedback([0x88, 0, 100]);
        b.feedback([0x99, 0, 0]);
        assert_eq!(b.colors(), [0, 0]);
        assert_eq!((b.frame()[20], b.frame()[50]), (0, 0));
    }
    #[test]
    fn held_cue_is_local_to_its_bank_and_deck() {
        for d in 0..2 {
            let mut b = Bridge::default();
            let ch = 0x92 + d as u8;
            b.feedback([ch, 123, 127]);
            b.input(0, |_| panic!()).unwrap();
            for p in 0..8 {
                let i = 20 + 30 * d + p;
                let key = 1u128 << i;
                b.feedback([ch, p as u8, 66]);
                b.feedback([ch, 54 + p as u8, 80]);
                assert_eq!(b.frame()[i], 44);
                b.input(key, |_| Ok(())).unwrap();
                assert_eq!(b.frame()[i], 46);
                b.set_cue_bank(d, true);
                assert_eq!(b.frame()[i], 4);
                b.input(0, |_| Ok(())).unwrap();
                b.input(key, |_| Ok(())).unwrap();
                assert_eq!(b.frame()[i], 6);
                b.input(0, |_| Ok(())).unwrap();
                assert_eq!(b.frame()[i], 4);
                b.set_cue_bank(d, false);
                assert_eq!(b.frame()[i], 44);
            }
        }
    }
    #[test]
    fn profile_change_clears_palette_and_keeps_mixer() {
        let mut b = Bridge::default();
        b.feedback([0x99, 29, 127]);
        b.feedback([0x98, 1, 127]);
        assert!(b.fallback_colors());
        b.feedback([0x98, 1, 96]);
        assert!(!b.fallback_colors());
        assert_eq!(b.frame()[21], 72);
        b.feedback([0x9e, 29, 127]);
        assert!(b.mix_profile && b.jog_profile && !b.rgb_profile);
        assert_eq!(b.frame()[21], 0);
        b.feedback([0x9e, 1, 127]);
        assert_eq!(b.frame()[21], 14);
        b.feedback([0x99, 28, 127]);
        assert_eq!(b.frame()[21], 0);
        assert_eq!(b.led[3], Some(true));
        b.feedback([0x99, 7, 97]);
        assert_eq!(b.frame()[57], 72);
        b.feedback([0x9c, 29, 127]);
        assert!(!b.rgb_profile && !b.mix_profile && b.jog_profile);
        assert_eq!(b.frame()[57], 0);
    }
}
