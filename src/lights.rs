//! Output image: 105 values. Report ID 0x80 is added only by the HID writer.
use crate::decode::{jog_delta, Report};
pub type Image = [u8; 105];
pub const DARK: Image = [0; 105];
pub const RAINBOW: [u8; 8] = [1, 3, 5, 7, 9, 11, 14, 15];
pub const WHITE: u8 = 18;
pub const BASE: [u8; 2] = [11, 14];
pub const fn lit(hue: u8) -> u8 {
    hue * 4 + 2
}
pub fn segments(raw: u16) -> usize {
    ((raw.min(4095) as usize * 9 + 2047) / 4095).min(9)
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Panel {
    pub held: u128,
    pub ticks: [i64; 2],
    pub faders: [u16; 2],
    pub pad_mask: [u8; 2],
    pub touched: [bool; 2],
    pub moved: [bool; 2],
    initial: Option<[u16; 2]>,
    last: Option<[u32; 2]>,
    seeded: bool,
}
impl Panel {
    pub fn down(&self, i: usize) -> bool {
        self.held & (1u128 << i) != 0
    }
    pub fn update(&mut self, r: Report) -> bool {
        match r {
            Report::Buttons { bits, .. } => {
                let press = bits & !self.held;
                let changed = bits != self.held;
                self.held = bits;
                if self.seeded {
                    for i in 0..2 {
                        self.pad_mask[i] |= ((press >> (20 + 30 * i)) & 255) as u8;
                        self.touched[i] |= press & (1 << (80 + i)) != 0;
                    }
                }
                self.seeded = true;
                changed
            }
            Report::Analog(v) => {
                let old = self.faders;
                self.faders = [v[21], v[22]];
                let start = *self.initial.get_or_insert(self.faders);
                for i in 0..2 {
                    self.moved[i] |= self.faders[i].abs_diff(start[i]) >= 100;
                }
                old != self.faders
            }
            Report::Jogs(j) => {
                let Some(old) = self.last.replace(j) else {
                    return false;
                };
                for i in 0..2 {
                    self.ticks[i] += jog_delta(j[i], old[i]) as i64;
                }
                j != old
            }
        }
    }
    pub fn image(&self) -> Image {
        let mut frame = DARK;
        // Only illuminate additional buttons while held. Leave SHIFT, MIC and clip alone.
        for i in 0..73 {
            if !matches!(i, 12 | 42) && self.down(i) {
                frame[i] = lit(WHITE)
            }
        }
        for d in 0..2 {
            let base = d * 30;
            for (p, &hue) in RAINBOW.iter().enumerate() {
                let k = base + 20 + p;
                frame[k] = lit(if self.down(k) { WHITE } else { hue });
            }
            for (id, hue) in [(base + 28, 3), (base + 29, 7)] {
                frame[id] = lit(if self.down(id) { WHITE } else { hue });
            }
            let start = 74 + d * 6;
            frame[start..start + 6].fill(lit(if self.down(80 + d) { WHITE } else { BASE[d] }));
            let seg = segments(self.faders[d]);
            let m = 87 + 9 * d;
            frame[m..m + seg].fill(126);
        }
        frame
    }
}
#[derive(Default, Clone, PartialEq, Eq)]
pub struct View {
    pub panel: Panel,
    pub hz: u32,
    pub active: bool,
    pub ready: bool,
    pub sent: u64,
    pub failed: String,
    pub standby: bool,
    pub cleared: bool,
}
impl View {
    pub fn report(&self) -> String {
        let p = &self.panel;
        format!("MX2 RGB   HID 17CC:2420\nconnected={}  active={}  hz={}  frames={}  cleared={}\nA pads={:08b} touch={} fader={}\nB pads={:08b} touch={} fader={}\nerror={}\n",self.ready,self.active,self.hz,self.sent,self.cleared,p.pad_mask[0],p.touched[0],p.moved[0],p.pad_mask[1],p.touched[1],p.moved[1],self.failed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn buttons(bits: u128) -> Report {
        Report::Buttons {
            bits,
            encoders: [0; 6],
        }
    }
    #[test]
    fn ordered_banks() {
        let a = Panel::default().image();
        assert_eq!(&a[20..28], &[6, 14, 22, 30, 38, 46, 58, 62]);
        assert_eq!(a[20..30], a[50..60]);
        assert_eq!([a[28], a[29]], [14, 30]);
        assert_eq!(&a[74..80], &[46; 6]);
        assert_eq!(&a[80..86], &[58; 6]);
        assert!(a[86..].iter().all(|v| *v == 0));
    }
    #[test]
    fn pad_and_touch_are_independent() {
        let mut p = Panel::default();
        p.update(buttons(0));
        let original = p.image();
        p.update(buttons((1 << 20) | (1 << 57) | (1 << 81)));
        let f = p.image();
        assert_eq!(p.pad_mask, [1, 128]);
        assert_eq!(p.touched, [false, true]);
        assert_eq!([f[20], f[57]], [74; 2]);
        assert_eq!(&f[80..86], &[74; 6]);
        assert_eq!(&f[74..80], &[46; 6]);
        p.update(buttons(0));
        assert_eq!(p.image(), original);
    }
    #[test]
    fn fader_scale_is_local() {
        let mut p = Panel::default();
        let mut a = [0u16; 26];
        a[21] = 4095;
        a[22] = 0;
        p.update(Report::Analog(a));
        assert_eq!(p.moved, [false; 2]);
        let f = p.image();
        assert_eq!(f[87..96], [126; 9]);
        assert_eq!(f[96..105], [0; 9]);
        a[22] = 4095;
        p.update(Report::Analog(a));
        assert_eq!(p.moved, [false, true]);
        assert_eq!(p.image()[96..105], [126; 9]);
        for v in 0..4095 {
            assert!(segments(v) <= segments(v + 1))
        }
    }
    #[test]
    fn values_stay_in_range() {
        let mut p = Panel::default();
        p.update(buttons(u128::MAX));
        p.update(Report::Analog([65535; 26]));
        let f = p.image();
        for i in [12, 42, 73, 86] {
            assert_eq!(f[i], 0)
        }
        assert!(f.iter().all(|x| *x < 128));
        assert_eq!(DARK, [0; 105]);
        assert_eq!(p.pad_mask, [0, 0]);
    }
}
