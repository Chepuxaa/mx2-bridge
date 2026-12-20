//! Native input to djay. Mode changes are local. Only a physical touch-down
//! can begin scratching, so reconnects and SHIFT releases cannot stop the deck.
use crate::decode::jog_delta;
use std::io;
#[derive(Clone, PartialEq, Eq)]
pub struct Wheel {
    pub vinyl: bool,
    pub touch: bool,
    pub shift: bool,
    pub scratch: bool,
    pub ticks: i64,
    pub moves: [u64; 3],
    pub touches: u64,
    last: Option<u32>,
}
impl Default for Wheel {
    fn default() -> Self {
        Self {
            vinyl: true,
            touch: false,
            shift: false,
            scratch: false,
            ticks: 0,
            moves: [0; 3],
            touches: 0,
            last: None,
        }
    }
}
pub type Message = [u8; 3];
impl Wheel {
    pub fn keys(
        &mut self,
        deck: usize,
        bits: u128,
        old: Option<u128>,
        active: bool,
        mut send: impl FnMut(Message) -> io::Result<()>,
    ) -> io::Result<()> {
        let local = bits >> (30 * deck);
        let fresh = old.map_or(0, |p| local & !(p >> (30 * deck)));
        let finger = bits & (1u128 << (80 + deck)) != 0;
        let new_touch = old.is_some() && finger && !self.touch;
        let tt = fresh & (1 << 10) != 0;
        let jog = fresh & (1 << 11) != 0;
        self.touch = finger;
        self.shift = local & (1 << 12) != 0;
        if tt || jog {
            self.vinyl = tt && !jog;
            if active {
                for note in [34, 35] {
                    send([0x80 + deck as u8, note, 0])?
                }
            }
        }
        if new_touch {
            self.touches += 1;
        }
        if self.scratch && (!self.vinyl || !finger || !active) {
            send([0x80 + deck as u8, 33, 0])?;
            self.scratch = false;
        }
        if active && self.vinyl && new_touch && !self.shift && !self.scratch {
            send([0x90 + deck as u8, 33, 127])?;
            self.scratch = true;
        }
        Ok(())
    }
    pub fn route(&self) -> usize {
        if self.shift {
            2
        } else if self.scratch {
            1
        } else {
            0
        }
    }
    pub fn rotate(
        &mut self,
        deck: usize,
        new: u32,
        active: bool,
        mut send: impl FnMut(Message) -> io::Result<()>,
    ) -> io::Result<()> {
        let Some(old) = self.last.replace(new) else {
            return Ok(());
        };
        let mut delta = jog_delta(new, old);
        if delta == 0 {
            return Ok(());
        }
        self.ticks += i64::from(delta);
        if !active {
            return Ok(());
        }
        let route = self.route();
        let (channel, cc) = match route {
            2 => (deck + 2, 19),
            1 => (deck, 19),
            _ => (deck, 20),
        };
        while delta != 0 {
            let part = delta.clamp(-63, 63);
            send([0xb0 + channel as u8, cc, (64 + part) as u8])?;
            self.moves[route] += 1;
            delta -= part;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_scratch_from_initial_touch_or_late_enable() {
        let mut w = Wheel::default();
        let f = 1u128 << 80;
        w.keys(0, f, None, true, |_| panic!()).unwrap();
        w.keys(0, 0, Some(f), true, |_| panic!()).unwrap();
        w.keys(0, f, Some(0), false, |_| panic!()).unwrap();
        w.keys(0, f, Some(f), true, |_| panic!()).unwrap();
        w.rotate(0, 100, true, |_| panic!()).unwrap();
        w.rotate(0, 100, true, |_| panic!()).unwrap();
        assert!(!w.scratch);
    }
    #[test]
    fn fast_rotations_never_lose_ticks() {
        for n in -480i32..=480 {
            let mut w = Wheel::default();
            let mut total = 0;
            w.rotate(0, 500, true, |_| panic!()).unwrap();
            w.rotate(0, (500 + n) as u32, true, |m| {
                assert_eq!(&m[..2], &[0xb0, 20]);
                assert!((1..=127).contains(&m[2]) && m[2] != 64);
                total += m[2] as i32 - 64;
                Ok(())
            })
            .unwrap();
            assert_eq!(total, n);
        }
    }
    #[test]
    fn shift_seek_then_release_original_note() {
        let f = 1u128 << 81;
        let sh = 1u128 << 42;
        let mut w = Wheel::default();
        let mut data = vec![];
        let mut tx = |m| {
            data.push(m);
            Ok(())
        };
        w.rotate(1, 906, true, &mut tx).unwrap();
        w.keys(1, f, Some(0), true, &mut tx).unwrap();
        w.rotate(1, 10, true, &mut tx).unwrap();
        w.keys(1, f | sh, Some(f), true, &mut tx).unwrap();
        w.rotate(1, 9, true, &mut tx).unwrap();
        w.keys(1, sh, Some(f | sh), true, &mut tx).unwrap();
        w.keys(1, 0, Some(sh), true, &mut tx).unwrap();
        w.rotate(1, 10, true, &mut tx).unwrap();
        assert_eq!(
            data,
            [
                [0x91, 33, 127],
                [0xb1, 19, 127],
                [0xb1, 19, 65],
                [0xb3, 19, 63],
                [0x81, 33, 0],
                [0xb1, 20, 65]
            ]
        );
        assert_eq!(w.moves, [1, 2, 1]);
    }
    #[test]
    fn jog_mode_forces_release_and_ignores_top() {
        let mut w = Wheel::default();
        let f = 1u128 << 80;
        let jog = 1u128 << 11;
        let mut data = vec![];
        let mut tx = |m| {
            data.push(m);
            Ok(())
        };
        w.keys(0, f, Some(0), true, &mut tx).unwrap();
        w.keys(0, f | jog, Some(f), true, &mut tx).unwrap();
        w.keys(0, 0, Some(f | jog), true, &mut tx).unwrap();
        w.keys(0, f, Some(0), true, &mut tx).unwrap();
        assert!(!w.vinyl && !w.scratch);
        assert_eq!(
            data,
            [[0x90, 33, 127], [0x80, 34, 0], [0x80, 35, 0], [0x80, 33, 0]]
        );
    }
}
