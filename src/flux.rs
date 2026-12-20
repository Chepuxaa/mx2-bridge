//! FLX toggles djay Deck Slip. REV uses Censor (held reverse with slip).
//! Both keys have fixed addresses, including when SHIFT changes mid-press.
use crate::{
    bridge::Bridge,
    lights::{lit, Image},
};
use std::io;
const NAMES: [&str; 2] = ["FLX", "REV"];
const HUES: [u8; 2] = [9, 1];
fn msg(deck: usize, k: usize, down: bool) -> [u8; 3] {
    [
        (if down { 0x90 } else { 0x80 }) + deck as u8,
        8 + k as u8,
        if down { 127 } else { 0 },
    ]
}
impl Bridge {
    pub(crate) fn flux_keys(
        &mut self,
        bits: u128,
        old: u128,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for d in 0..2 {
            for k in 0..2 {
                let key = 1u128 << (30 * d + 8 + k);
                if (bits ^ old) & key == 0 {
                    continue;
                }
                let on = bits & key != 0;
                if on == self.flux_down[d][k] || (on && !self.flux_profile) {
                    continue;
                }
                send(msg(d, k, on))?;
                self.flux_down[d][k] = on;
                self.flux_tx[d][k] += 1;
                self.tx += 1;
                self.last_out = format!(
                    "{} {}   ·   {}",
                    ["A", "B"][d],
                    NAMES[k],
                    if on {
                        "нажата"
                    } else {
                        "отпущена"
                    }
                );
            }
        }
        Ok(())
    }
    pub fn release_flux(
        &mut self,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        // Make a best effort to release BOTH decks, starting with held REV.
        let mut failure = None;
        for k in [1, 0] {
            for d in 0..2 {
                if self.flux_down[d][k] {
                    match send(msg(d, k, false)) {
                        Ok(()) => {
                            self.flux_down[d][k] = false;
                            self.tx += 1;
                            self.flux_tx[d][k] += 1;
                        }
                        Err(e) => {
                            failure.get_or_insert(e);
                        }
                    }
                }
            }
        }
        failure.map_or(Ok(()), Err)
    }
    pub(crate) fn clear_flux_profile(&mut self) {
        self.clear_loop_profile();
        self.flux_profile = false;
        self.flux_led = [[None; 2]; 2];
    }
    pub(crate) fn flux_feedback(&mut self, d: usize, k: usize, on: bool) {
        self.flux_profile = true;
        self.flux_led[d][k] = Some(on);
        self.flux_rx[d][k] += 1;
        self.rx += 1;
        self.last_in = format!(
            "{} {}   ·   {}",
            ["A", "B"][d],
            NAMES[k],
            if on { "вкл" } else { "выкл" }
        );
    }
    pub(crate) fn flux_lights(&self, frame: &mut Image) {
        if !self.flux_profile {
            return;
        }
        for d in 0..2 {
            for (k, &h) in HUES.iter().enumerate() {
                let active = self.flux_led[d][k] == Some(true) || (k == 1 && self.flux_down[d][k]);
                frame[30 * d + 8 + k] = if active { lit(h) } else { 4 * h };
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
    fn flux_profile_keeps_transport_and_starts_without_phantom_presses() {
        let mut b = Bridge::default();
        let held = (1 << 9) | (1 << 38);
        assert!(run(&mut b, &[held]).is_empty());
        b.feedback([0x92, 93, 127]);
        b.feedback([0x93, 92, 0]);
        assert!(b.flux_profile && b.eq_profile && b.pro_profile && b.jog_profile);
        assert_eq!(b.led, [Some(true), None, None, Some(false)]);
        assert!(run(&mut b, &[held, 0]).is_empty());
        assert_eq!(run(&mut b, &[1 << 29, 0]), [[0x90, 29, 127], [0x80, 29, 0]]);
        b.feedback([0x92, 28, 127]);
        assert!(!b.flux_profile && b.eq_profile);
        assert!(run(&mut b, &[held, 0]).is_empty());
        assert_eq!(b.frame()[9], 0);
    }
    #[test]
    fn held_reverse_has_one_note_pair_even_with_shift_changes() {
        for d in 0..2 {
            let mut b = Bridge::default();
            b.feedback([0x92 + d, 9, 0]);
            let rev = 1u128 << (d * 30 + 9);
            let shift = 1u128 << (d * 30 + 12);
            let expected = [[0x90 + d, 9, 127], [0x80 + d, 9, 0]];
            assert_eq!(run(&mut b, &[0, rev, rev, rev | shift, shift, 0]), expected);
            assert_eq!(run(&mut b, &[shift, shift | rev, rev, 0]), expected);
            assert_eq!(b.flux_led[d as usize][0], None);
            assert_eq!(b.flux_down, [[false; 2]; 2]);
        }
    }
    #[test]
    fn slip_follows_feedback_and_is_independent_of_reverse() {
        let mut b = Bridge::default();
        b.feedback([0x92, 8, 0]);
        b.feedback([0x93, 8, 0]);
        let original = b.frame();
        assert_eq!(run(&mut b, &[0, 1 << 8, 0]), [[0x90, 8, 127], [0x80, 8, 0]]);
        assert_eq!(b.frame(), original);
        b.feedback([0x92, 8, 127]);
        assert_eq!(run(&mut b, &[1 << 39]), [[0x91, 9, 127]]);
        let mut frame = b.frame();
        assert_eq!([frame[8], frame[9], frame[38], frame[39]], [38, 4, 36, 6]);
        frame[8] = 36;
        frame[39] = 4;
        assert_eq!(frame, original);
        b.feedback([0x93, 9, 127]);
        assert_eq!(run(&mut b, &[0]), [[0x81, 9, 0]]);
        b.feedback([0x83, 9, 64]);
        assert_eq!(b.frame()[8], 38);
        b.feedback([0x92, 8, 0]);
        assert_eq!(b.frame(), original);
    }
    #[test]
    fn switching_profiles_releases_both_decks_without_retrigger() {
        let mut b = Bridge::default();
        b.feedback([0x92, 8, 0]);
        let rev = (1 << 9) | (1 << 39);
        run(&mut b, &[0, rev]);
        b.feedback([0x93, 29, 127]);
        let mut data = vec![];
        b.release_flux(|m| {
            data.push(m);
            Ok(())
        })
        .unwrap();
        assert_eq!(data, [[0x80, 9, 0], [0x81, 9, 0]]);
        b.feedback([0x92, 93, 127]);
        assert!(run(&mut b, &[rev, 0]).is_empty());
        b.release_flux(|_| panic!()).unwrap();
    }
}
