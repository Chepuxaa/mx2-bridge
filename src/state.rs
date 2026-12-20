use crate::decode::*;
use std::collections::VecDeque;

pub const STEPS: [&str; 9] = [
    "A PLAY",
    "A TOUCH",
    "A JOG",
    "A TEMPO",
    "B PLAY",
    "B TOUCH",
    "B JOG",
    "B TEMPO",
    "CROSSFADER",
];
#[derive(Clone, Default, PartialEq, Eq)]
pub struct State {
    pub connected: bool,
    pub hz: u32,
    pub error: String,
    pub checks: [bool; 9],
    pub bits: u128,
    armed: u128,
    enc: Option<[u8; 6]>,
    pub analog: Option<[u16; 26]>,
    start: [u16; 26],
    notified: [u16; 26],
    prev: Option<[u32; 2]>,
    pub turn: [i64; 2],
    pub last_sign: [i32; 2],
    pub recent: VecDeque<(&'static str, String)>,
}
impl State {
    pub fn down(&self, i: usize) -> bool {
        self.bits & (1u128 << i) != 0
    }
    pub fn count(&self) -> usize {
        self.checks.iter().filter(|b| **b).count()
    }
    fn note(&mut self, label: &'static str, value: String, replace: bool) {
        if replace && self.recent.front().is_some_and(|r| r.0 == label) {
            self.recent.pop_front();
        }
        self.recent.push_front((label, value));
        self.recent.truncate(4);
    }
    pub fn feed(&mut self, report: Report) {
        match report {
            Report::Buttons { bits, encoders } => {
                let old = self.enc.replace(encoders);
                let changed = bits ^ self.bits;
                self.bits = bits;
                let Some(old) = old else { return };
                for (i, &label) in BUTTONS.iter().enumerate() {
                    let flag = 1u128 << i;
                    if changed & flag == 0 {
                        continue;
                    }
                    if self.down(i) {
                        self.armed |= flag
                    } else if self.armed & flag != 0 {
                        self.armed &= !flag;
                        if let Some(idx) = match i {
                            29 => Some(0),
                            80 => Some(1),
                            59 => Some(4),
                            81 => Some(5),
                            _ => None,
                        } {
                            self.checks[idx] = true;
                        }
                    }
                    self.note(
                        label,
                        if self.down(i) {
                            "нажато"
                        } else {
                            "отпущено"
                        }
                        .to_owned(),
                        false,
                    );
                }
                for i in 0..6 {
                    let diff = encoder_delta(encoders[i], old[i]);
                    if diff != 0 {
                        self.note(ENCODERS[i], format!("{diff:+}"), true);
                    }
                }
            }
            Report::Analog(v) => {
                if self.analog.replace(v).is_none() {
                    self.start = v;
                    self.notified = v;
                    return;
                }
                for i in 0..26 {
                    if v[i] > 4095 || self.start[i] > 4095 {
                        continue;
                    }
                    if v[i].abs_diff(self.start[i]) >= 82 {
                        if let Some(id) = match i {
                            23 => Some(8),
                            24 => Some(3),
                            25 => Some(7),
                            _ => None,
                        } {
                            self.checks[id] = true
                        }
                    }
                    if v[i].abs_diff(self.notified[i]) >= 10
                        || (v[i] != self.notified[i] && (v[i] == 0 || v[i] == 4095))
                    {
                        self.notified[i] = v[i];
                        self.note(ANALOGS[i], format!("{} / 4095", v[i]), true);
                    }
                }
            }
            Report::Jogs(j) => {
                let Some(prev) = self.prev.replace(j) else {
                    return;
                };
                for i in 0..2 {
                    let delta = jog_delta(j[i], prev[i]);
                    if delta == 0 {
                        continue;
                    }
                    self.turn[i] += delta as i64;
                    self.last_sign[i] = delta.signum();
                    if self.turn[i].abs() >= 10 {
                        self.checks[i * 4 + 2] = true
                    }
                    self.note(
                        if i == 0 { "A JOG" } else { "B JOG" },
                        format!("{:+} тиков", self.turn[i]),
                        true,
                    );
                }
            }
        }
    }
    pub fn report(&self) -> String {
        let mut out = format!(
            "Traktor MX2  |  Native HID  |  {}/9\nСтатус: {}  {} Гц  {}\n",
            self.count(),
            if self.connected {
                "подключён"
            } else {
                "ожидание"
            },
            self.hz,
            self.error
        );
        for (i, name) in STEPS.iter().enumerate() {
            out += &format!("[{}] {name}\n", if self.checks[i] { "+" } else { " " })
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn press(s: &mut State, bits: u128) {
        s.feed(Report::Buttons {
            bits,
            encoders: [0; 6],
        })
    }
    #[test]
    fn inputs_already_held_do_not_pass() {
        let mut s = State::default();
        press(&mut s, (1 << 29) | (1 << 80));
        press(&mut s, 0);
        s.feed(Report::Jogs([77, 999]));
        s.feed(Report::Analog([2000; 26]));
        s.feed(Report::Analog([2006; 26]));
        assert_eq!(s.count(), 0);
        assert!(s.recent.len() <= 2);
    }
    #[test]
    fn nine_separate_checks() {
        let mut s = State::default();
        press(&mut s, 0);
        for (n, i) in [29, 80, 59, 81].into_iter().enumerate() {
            press(&mut s, 1 << i);
            assert_eq!(s.count(), n);
            press(&mut s, 0);
            assert_eq!(s.count(), n + 1);
        }
        s.feed(Report::Jogs([957, 4]));
        s.feed(Report::Jogs([14, 950]));
        assert_eq!(s.turn, [17, -14]);
        let mut a = [2048; 26];
        s.feed(Report::Analog(a));
        a[21] = 3000;
        s.feed(Report::Analog(a));
        assert_eq!(s.count(), 6);
        for i in [24, 25, 23] {
            a[i] = 1800;
            s.feed(Report::Analog(a));
        }
        assert_eq!(s.count(), 9);
    }
}
