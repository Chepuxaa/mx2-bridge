//! Monitor only the two master output meters. djay returns a 7-bit scale,
//! not a limiter flag. Never substitute a pre-fader deck or a volume knob.
use crate::bridge::Bridge;
use std::time::{Duration, Instant};

const HOLD: Duration = Duration::from_millis(300);
const LOST: Duration = Duration::from_millis(750);
const TEST: Duration = Duration::from_millis(850);

#[derive(Clone, PartialEq, Eq, Default)]
pub struct Peak {
    pub received: [u64; 2],
    pub maxima: [u8; 2],
    pub full_scale: [u64; 2],
    pub writes: [u64; 2],
    last: [Option<Instant>; 2],
    deadline: Option<Instant>,
    test_until: Option<Instant>,
}

impl Bridge {
    pub(crate) fn master_event(&mut self, side: usize, v: u8, at: Instant) {
        self.master[side] = Some(v);
        self.peak.last[side] = Some(at);
        self.peak.received[side] += 1;
        self.peak.maxima[side] = self.peak.maxima[side].max(v);
        self.rx += 1;
        // Test each arriving sample, even if a lower sample follows it in
        // the same HID cycle. Only full-scale events extend the deadline.
        if v == 127 {
            self.peak.full_scale[side] += 1;
            self.peak.deadline = Some(at + HOLD);
            self.clip_on = true;
        }
    }

    pub fn master_tick(&mut self, now: Instant, test: bool) {
        for d in 0..2 {
            if self.peak.last[d].is_some_and(|t| now.saturating_duration_since(t) >= LOST) {
                self.master[d] = Some(0);
                self.peak.last[d] = None;
            }
        }
        if test {
            self.peak.test_until = Some(now + TEST);
        }
        self.clip_test = self.peak.test_until.is_some_and(|t| now < t);
        self.clip_on = self.peak.deadline.is_some_and(|t| now < t);
    }

    pub fn reset_master(&mut self) {
        self.master = [None; 2];
        self.peak.last = [None; 2];
        self.peak.deadline = None;
        self.peak.test_until = None;
        self.clip_on = false;
        self.clip_test = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_master_peak_triggers_the_red_light() {
        let mut b = Bridge::default();
        b.osc_live = true;
        b.meters = [9; 2];
        b.feedback([0x92, 29, 127]);
        let original = b.frame();
        for m in [
            [0xb1, 64, 127],
            [0xb0, 66, 127],
            [0x90, 64, 127],
            [0xb0, 64, 128],
            [0xb2, 32, 127],
        ] {
            b.feedback(m);
        }
        assert_eq!(b.master, [None; 2]);
        for v in 0..=126 {
            b.feedback([0xb0, 64, v]);
            b.feedback([0xb0, 65, v]);
            assert_eq!(b.frame(), original);
        }
        b.feedback([0xb0, 64, 127]);
        b.feedback([0xb0, 64, 1]);
        let mut f = b.frame();
        assert_eq!(f[86], 6);
        f[86] = 0;
        assert_eq!(f, original);
        assert!(b.eq_profile);
        assert_eq!(b.peak.full_scale, [1, 0]);
        assert_eq!(b.tx, 0);
    }
    #[test]
    fn other_side_can_retrigger_lower_levels_do_not_extend_hold() {
        let mut b = Bridge::default();
        let now = Instant::now();
        let ms = |t| now + Duration::from_millis(t);
        b.master_event(0, 127, ms(0));
        b.master_event(0, 32, ms(10));
        b.master_tick(ms(249), false);
        assert!(b.clip_on);
        b.master_event(1, 127, ms(250));
        b.master_event(0, 126, ms(400));
        b.master_tick(ms(549), false);
        assert!(b.clip_on);
        b.master_tick(ms(550), false);
        assert!(!b.clip_on);
        b.master_tick(ms(1200), false);
        assert_eq!(b.master, [Some(0), Some(0)]);
        assert_eq!(b.peak.full_scale, [1, 1]);
        assert_eq!(b.frame()[86], 0);
    }
    #[test]
    fn lamp_test_does_not_change_peak_data_or_send_midi() {
        let mut b = Bridge::default();
        let now = Instant::now();
        b.master_tick(now, true);
        assert!(b.clip_test && !b.clip_on);
        assert_eq!(b.frame()[86], 6);
        b.master_tick(now + TEST, false);
        assert_eq!(b.frame()[86], 0);
        assert_eq!(b.tx, 0);
        assert_eq!(b.peak.received, [0, 0]);
        assert_eq!(b.peak.full_scale, [0, 0]);
        b.master_event(1, 127, now + TEST);
        b.reset_master();
        assert_eq!(b.frame()[86], 0);
        assert_eq!(b.master, [None; 2]);
    }
}
