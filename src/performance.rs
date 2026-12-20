//! Dedicated manual FX, key gestures, monitor and microphone controls.
//! Input channels 11/12, state returns on 2/3 (zero based).
use crate::{
    bridge::Bridge,
    eq::value,
    lights::{lit, Image},
};
use std::{io, time::Instant};
const DECK: [&str; 2] = ["A", "B"];
const LEVELS: [&str; 3] = ["MAIN", "Наушники · MIX", "Наушники · VOL"];
const LOCK: u8 = 46;
const CUE: u8 = 47;
const MIC: u8 = 48;
// 49 is djay's legacy FX Active, which can turn on FX 1. Never send it.
const SLOT: u8 = 50;
const DOWN: u8 = 53;
const UP: u8 = 54;
const RESET: u8 = 55;
const NEXT: u8 = 56;

#[derive(Clone, PartialEq, Eq, Default)]
pub struct Performance {
    pub profile: bool,
    pub mst_profile: bool,
    pub master: [Option<bool>; 2],
    pub tempo_held: [u8; 2],
    pub(crate) tempo_hits: [[u32; 2]; 2],
    // KEY LOCK, headphone CUE, microphone, legacy FX Active, three slots
    state: [[Option<bool>; 7]; 2],
    saved_fx: [u8; 2],
    // Cover rapid gestures before the corresponding MIDI returns arrive.
    pending_fx: [[Option<(bool, Instant)>; 3]; 2],
    held: [bool; 2],
    used: [bool; 2],
    // Each unit controls one deck. Switching a target never changes audio.
    swapped: [bool; 2],
    anchor: [Option<u16>; 11],
    started: [bool; 11],
    levels: [Option<u8>; 3],
    fx_values: [[Option<u8>; 6]; 2],
    hits: [[u32; 13]; 2],
    turns: [u32; 11],
    when: Option<Instant>,
    pub label: String,
    pub detail: String,
}
impl Performance {
    // Fresh HID seed after detach. Keep all djay feedback and the current bank.
    pub(crate) fn reset_input(&mut self) {
        self.anchor = [None; 11];
        self.started = [false; 11];
        self.held = [false; 2];
        self.used = [false; 2];
        self.tempo_held = [0; 2];
        self.pending_fx = [[None; 3]; 2];
    }

    pub(crate) fn disconnect(&mut self) {
        if self.profile {
            *self = Self::default();
        }
    }
    pub(crate) fn show(&mut self, label: impl Into<String>, detail: impl Into<String>) {
        self.when = Some(Instant::now());
        self.label = label.into();
        self.detail = detail.into();
    }
    pub fn recent(&self) -> bool {
        self.profile && self.when.is_some_and(|t| t.elapsed().as_secs() < 3)
    }
    pub(crate) fn key_held(&self, d: usize) -> bool {
        self.profile && self.held[d]
    }
    fn target(&self, u: usize) -> usize {
        u ^ usize::from(self.swapped[u])
    }
    fn pending_slot(&self, d: usize, i: usize) -> Option<bool> {
        self.pending_fx[d][i]
            .filter(|(_, t)| t.elapsed().as_millis() < 350)
            .map(|(on, _)| on)
    }
    fn slot(&self, d: usize, i: usize) -> Option<bool> {
        self.pending_slot(d, i).or(self.state[d][4 + i])
    }
    fn active_fx(&self, d: usize) -> u8 {
        (0..3).fold(0, |mask, i| {
            mask | (u8::from(self.slot(d, i) == Some(true)) << i)
        })
    }
    pub(crate) fn reply(&mut self, status: u8, n: u8, v: u8) -> bool {
        if v > 127 || !matches!(status & 15, 2 | 3) {
            return false;
        }
        let d = usize::from(status & 1);
        match (status >> 4, n) {
            (8 | 9, 14) => {
                self.master[d] = Some(status >> 4 == 9 && v > 0);
            }
            (8 | 9, LOCK..=52) if n != MIC || d == 0 => {
                let on = status >> 4 == 9 && v > 0;
                if n >= SLOT {
                    let i = usize::from(n - SLOT);
                    let expected = self.pending_slot(d, i);
                    if expected == Some(on) || expected.is_none() {
                        self.pending_fx[d][i] = None;
                        if on {
                            // An effect enabled in djay replaces the suspended combination.
                            self.saved_fx[d] = 0;
                        }
                    }
                }
                self.state[d][usize::from(n - LOCK)] = Some(on);
                if n == LOCK && self.profile {
                    self.show(
                        format!("{} · KEY LOCK {}", DECK[d], if on { "вкл" } else { "выкл" }),
                        if on {
                            "Зажми + MOVE или LOOP"
                        } else {
                            "Темп меняет тональность"
                        },
                    );
                }
            }
            (11, 1..=6) => self.fx_values[d][usize::from(n - 1)] = Some(v),
            (11, 56..=58) if d == 0 => self.levels[usize::from(n - 56)] = Some(v),
            _ => return false,
        }
        true
    }
    pub(crate) fn lights(&self, img: &mut Image) {
        if !self.profile {
            return;
        }
        let lamp = |on: Option<bool>, color: u8| match on {
            Some(true) => lit(color),
            Some(false) => 4 * color,
            None => 0,
        };
        for d in 0..2 {
            img[15 + 30 * d] = lamp(self.state[d][0], 11);
            if self.mst_profile {
                img[14 + 30 * d] = lamp(self.master[d], 11);
            }
            img[63 + 4 * d] = lamp(self.state[d][1], 11);
            for u in 0..2 {
                img[60 + 4 * d + u] = lamp(Some(self.target(u) == d), 3);
            }
            let deck = self.target(d);
            img[30 * d] = if self.saved_fx[deck] != 0 {
                lit(1)
            } else if self.state[deck][4..].contains(&Some(true)) {
                lit(3)
            } else {
                0
            };
            for k in 1..4 {
                img[30 * d + k] = lamp(self.state[deck][3 + k], 3);
            }
        }
        img[73] = if self.state[0][2] == Some(true) {
            lit(crate::lights::WHITE)
        } else {
            4 * crate::lights::WHITE
        };
    }
    pub(crate) fn report(&self) -> String {
        format!("performance={} [lock,cue,mic,fxActive,1,2,3]={:?} levels={:?} targets={:?} FX={:?} hits={:?} turns={:?} kill_saved={:?} last={} {}\n",
            self.profile,self.state,self.levels,[self.target(0),self.target(1)],self.fx_values,self.hits,self.turns,self.saved_fx,self.label,self.detail)
            + &format!("mst={} master={:?} [mst,reset]={:?} held={:?}\n",self.mst_profile,self.master,self.tempo_hits,self.tempo_held)
    }
}
impl Bridge {
    fn perf_note(
        &mut self,
        d: usize,
        n: u8,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for m in [[0x9b + d as u8, n, 127], [0x8b + d as u8, n, 0]] {
            send(m)?;
            self.tx += 1;
        }
        self.perf.hits[d][usize::from(n - LOCK)] += 1;
        Ok(())
    }
    fn toggle_slot(
        &mut self,
        d: usize,
        i: usize,
        send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        let before = self.perf.slot(d, i);
        self.perf_note(d, SLOT + i as u8, send)?;
        self.perf.pending_fx[d][i] = before.map(|on| (!on, Instant::now()));
        Ok(())
    }
    fn kill_fx(
        &mut self,
        d: usize,
        clear: bool,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        let active = self.perf.active_fx(d);
        let saved = self.perf.saved_fx[d];
        let restore = !clear && active == 0 && saved != 0;
        let mask = if restore { saved } else { active };
        // The three slot commands are toggles, not absolute setters.
        // Never send a toggle to a slot with an unknown state.
        if restore && (0..3).any(|i| mask & (1 << i) != 0 && self.perf.slot(d, i).is_none()) {
            self.perf.show("FX KILL", "Жду состояние FX от djay");
            return Ok(());
        }
        for i in 0..3 {
            if mask & (1 << i) != 0 {
                self.toggle_slot(d, i, &mut send)?;
            }
        }
        self.perf.saved_fx[d] = if clear || restore { 0 } else { active };
        self.perf.show(
            format!("{} · FX KILL", DECK[d]),
            if clear {
                "Память очищена"
            } else if restore {
                "Эффекты возвращены"
            } else if active != 0 {
                "Ещё раз → вернуть FX"
            } else {
                "Нет активных эффектов"
            },
        );
        Ok(())
    }
    pub(crate) fn performance_keys(
        &mut self,
        bits: u128,
        old: u128,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        if !self.perf.profile {
            return Ok(());
        }
        let pressed = |i: usize| (bits & !old) & (1u128 << i) != 0;
        for d in 0..2 {
            if pressed(15 + 30 * d) {
                self.perf.held[d] = true;
                self.perf.used[d] = false;
            }
            if pressed(63 + 4 * d) {
                self.perf_note(d, CUE, &mut send)?;
                self.perf
                    .show(format!("{} · CUE", DECK[d]), "Прослушивание в наушниках");
            }
            for u in 0..2 {
                if pressed(60 + 4 * d + u) {
                    self.perf.swapped[u] = u != d;
                    self.perf.started[4 * u..4 * u + 4].fill(false);
                    self.perf.show(
                        format!("FX {} → {}", u + 1, DECK[d]),
                        "Управление верхним блоком",
                    );
                }
            }
        }
        if pressed(73) {
            self.perf_note(0, MIC, &mut send)?;
            self.perf.show("MIC", "Вход микрофона djay");
        }
        // Both units can point to the same deck. Process KILL only once
        // per deck and give SHIFT + KILL priority over all slot buttons.
        let mut kills = [None; 2];
        for u in 0..2 {
            if pressed(30 * u) {
                let d = self.perf.target(u);
                kills[d] = Some(self.jogs[u].shift || kills[d] == Some(true));
            }
        }
        for (d, clear) in kills.iter().enumerate() {
            if let Some(clear) = clear {
                self.kill_fx(d, *clear, &mut send)?;
            }
        }
        for u in 0..2 {
            let d = self.perf.target(u);
            if kills[d].is_some() {
                continue;
            }
            for k in 1..4 {
                if !pressed(30 * u + k) {
                    continue;
                }
                let shift = self.jogs[u].shift;
                if shift {
                    self.perf_note(d, NEXT + k as u8 - 1, &mut send)?;
                } else {
                    self.toggle_slot(d, k - 1, &mut send)?;
                    self.perf.saved_fx[d] = 0;
                }
                self.perf.show(
                    format!("{} · FX {k}", DECK[d]),
                    if shift {
                        "Следующий эффект"
                    } else {
                        "Включить / выключить"
                    },
                );
            }
        }
        Ok(())
    }
    // Process release after the counters. A final step and release can share one HID frame.
    pub(crate) fn finish_key(
        &mut self,
        bits: u128,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for d in 0..2 {
            if self.perf.key_held(d) && bits & (1u128 << (15 + 30 * d)) == 0 {
                self.perf.held[d] = false;
                if !self.perf.used[d] {
                    self.perf_note(d, LOCK, &mut send)?;
                }
            }
        }
        Ok(())
    }
    pub(crate) fn transpose(
        &mut self,
        d: usize,
        delta: i32,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.perf.used[d] = true;
        let label = format!("{} · KEY LOCK", DECK[d]);
        if self.perf.state[d][0] != Some(true) {
            self.perf.show(label, "Сначала включи KEY LOCK");
            return Ok(());
        }
        let n = match delta.cmp(&0) {
            std::cmp::Ordering::Less => DOWN,
            std::cmp::Ordering::Greater => UP,
            _ => RESET,
        };
        for _ in 0..delta.unsigned_abs().max(1) {
            self.perf_note(d, n, &mut send)?;
        }
        self.perf.show(
            label,
            if delta == 0 {
                "Исходная тональность".into()
            } else {
                format!("Полутоны   {delta:+}")
            },
        );
        Ok(())
    }

    pub(crate) fn performance_input(
        &mut self,
        raw: &[u16; 26],
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        for i in 0..11 {
            let v = raw[if i < 8 { i } else { i + 10 }];
            if v > 4095 {
                continue;
            }
            let p = &mut self.perf;
            let old = *p.anchor[i].get_or_insert(v);
            if !p.profile {
                p.anchor[i] = Some(v);
                continue;
            }
            let first = !p.started[i];
            let (start, next) = (value(old), value(v));
            if start == next || v.abs_diff(old) < if first { 6 } else { 3 } {
                continue;
            }
            p.anchor[i] = Some(v);
            let mut cc = |d: usize, num: u8, val: u8| -> io::Result<()> {
                send([0xbb + d as u8, num, val])?;
                self.tx += 1;
                Ok(())
            };
            if i >= 8 {
                let j = i - 8;
                let num = 56 + j as u8;
                // With a known level, arm only at a physical crossing, including
                // the first motion. Do not send the previous physical level.
                if first {
                    if let Some(target) = p.levels[j] {
                        if !(start.min(next)..=start.max(next)).contains(&target) {
                            p.show(LEVELS[j], format!("Подхват   {next} → {target}"));
                            continue;
                        }
                        cc(0, num, target)?;
                        if target != next {
                            cc(0, num, next)?;
                        }
                    } else {
                        // No meter return on this setup. Keep djay pickup enabled.
                        cc(0, num, start)?;
                        cc(0, num, next)?;
                    }
                } else {
                    cc(0, num, next)?;
                }
                p.show(LEVELS[j], format!("Положение   {next} / 127"));
            } else {
                let u = i / 4;
                let d = p.target(u);
                let k = i % 4;
                let range = if k == 0 { 4..=6 } else { k as u8..=k as u8 };
                for n in range {
                    if first {
                        cc(d, n, start)?;
                    }
                    cc(d, n, next)?;
                }
                p.show(
                    format!("{} · FX", DECK[d]),
                    if k == 0 {
                        format!("Dry / Wet   {next} / 127")
                    } else {
                        format!("Параметр {k}   {next} / 127")
                    },
                );
            }
            p.started[i] = true;
            p.turns[i] += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready() -> Bridge {
        let mut b = Bridge::default();
        for d in 0..2 {
            b.feedback([0x92 + d, LOCK, 127]);
            b.feedback([0x92 + d, 115, 0]);
        }
        assert!(b.perf.profile && b.browse.profile);
        b.controls(0, [0; 6], |_| panic!()).unwrap();
        b
    }
    fn keys(b: &mut Bridge, bits: u128, pos: [u8; 6]) -> Vec<[u8; 3]> {
        let mut out = vec![];
        b.controls(bits, pos, |m| {
            out.push(m);
            Ok(())
        })
        .unwrap();
        out
    }
    fn analog(b: &mut Bridge, raw: &[u16; 26]) -> Vec<[u8; 3]> {
        let mut out = vec![];
        b.analog(raw, |m| {
            out.push(m);
            Ok(())
        })
        .unwrap();
        out
    }
    #[test]
    fn tap_and_both_encoders_on_each_deck() {
        for d in 0..2 {
            let bit = 1u128 << (15 + 30 * d);
            let ch = 0x9b + d as u8;
            let mut b = ready();
            assert!(keys(&mut b, bit, [0; 6]).is_empty());
            assert_eq!(
                keys(&mut b, 0, [0; 6]),
                [[ch, LOCK, 127], [ch - 16, LOCK, 0]]
            );
            let mut pos = [0; 6];
            for k in 0..2 {
                let idx = 3 * d + 1 + k;
                pos[idx] = 15;
                assert_eq!(
                    keys(&mut b, bit, pos),
                    [[ch, DOWN, 127], [ch - 16, DOWN, 0]]
                );
                pos[idx] = 1;
                assert_eq!(
                    keys(&mut b, 0, pos),
                    [[ch, UP, 127], [ch - 16, UP, 0]].repeat(2)
                );
                assert_eq!(
                    keys(&mut b, bit | (1 << (75 + 3 * d + k)), pos),
                    [[ch, RESET, 127], [ch - 16, RESET, 0]]
                );
                assert!(keys(&mut b, 0, pos).is_empty());
            }
            assert_eq!(b.loop_steps, [[0; 4]; 2]);
            assert_eq!(b.loop_presses, [[0; 4]; 2]);
        }
    }
    #[test]
    fn lock_off_swallow_gesture_then_restore_normal_loop() {
        let mut b = ready();
        b.feedback([0x82, LOCK, 64]);
        let pos = [0, 1, 1, 0, 0, 0];
        assert!(keys(&mut b, (1 << 15) | (1 << 75), pos).is_empty());
        assert!(keys(&mut b, 0, pos).is_empty());
        assert_eq!(keys(&mut b, 0, [0, 1, 2, 0, 0, 0]), [[0xb0, 18, 65]]);
        assert_eq!(b.frame()[15], 44);
        assert_eq!(b.frame()[45], lit(11));
    }
    #[test]
    fn independent_cues_mic_and_automatic_returns() {
        let mut b = ready();
        b.feedback([0x92, CUE, 127]);
        assert_eq!(b.frame()[63], lit(11));
        b.feedback([0x92, CUE, 0]);
        b.feedback([0x93, CUE, 127]);
        assert_eq!(b.frame()[67], lit(11));
        assert_eq!(b.tx, 0);
        let bits = (1 << 63) | (1 << 67) | (1 << 73);
        assert_eq!(
            keys(&mut b, bits, [0; 6]),
            [
                [0x9b, 47, 127],
                [0x8b, 47, 0],
                [0x9c, 47, 127],
                [0x8c, 47, 0],
                [0x9b, 48, 127],
                [0x8b, 48, 0]
            ]
        );
        assert!(keys(&mut b, bits, [0; 6]).is_empty());
        assert_eq!(b.frame()[73], 72);
        b.feedback([0x92, MIC, 0]);
        assert_eq!(b.frame()[73], 72);
        b.feedback([0x92, MIC, 127]);
        assert_eq!(b.frame()[73], lit(crate::lights::WHITE));
        b.feedback([0x82, MIC, 0]);
        assert_eq!(b.frame()[73], 72);
    }
    #[test]
    fn manual_fx_shift_and_assignment() {
        let mut b = ready();
        b.feedback([0x93, 50, 127]);
        assert!(keys(&mut b, 1 << 64, [0; 6]).is_empty());
        assert_eq!(b.frame()[1], lit(3));
        assert_eq!(
            keys(&mut b, 1 << 1, [0; 6]),
            [[0x9c, 50, 127], [0x8c, 50, 0]]
        );
        assert_eq!(
            keys(&mut b, (1 << 12) | (1 << 3), [0; 6]),
            [[0x9c, 58, 127], [0x8c, 58, 0]]
        );
        b.feedback([0x93, 50, 0]);
        assert!(keys(&mut b, 1, [0; 6]).is_empty());
        let mut v = [0; 26];
        assert!(analog(&mut b, &v).is_empty());
        v[0] = 2047;
        assert_eq!(
            analog(&mut b, &v),
            [
                [0xbc, 4, 0],
                [0xbc, 4, 64],
                [0xbc, 5, 0],
                [0xbc, 5, 64],
                [0xbc, 6, 0],
                [0xbc, 6, 64]
            ]
        );
        v[7] = 4095;
        assert_eq!(analog(&mut b, &v), [[0xbc, 3, 0], [0xbc, 3, 127]]);
    }
    #[test]
    fn kill_restore_every_combination_on_both_decks() {
        for d in 0..2 {
            for mask in 0u8..8 {
                let mut b = ready();
                let ch = 0x92 + d as u8;
                let mut expected = vec![];
                b.feedback([ch, 49, 127]); // legacy state must not light KILL
                assert_eq!(b.frame()[30 * d], 0);
                for i in 0..3 {
                    let on = mask & (1 << i) != 0;
                    b.feedback([ch, SLOT + i, if on { 127 } else { 0 }]);
                    if on {
                        expected.extend([[ch + 9, SLOT + i, 127], [ch - 7, SLOT + i, 0]]);
                    }
                }
                let bit = 1u128 << (30 * d);
                assert_eq!(b.frame()[30 * d], if mask == 0 { 0 } else { lit(3) });
                assert_eq!(keys(&mut b, bit, [0; 6]), expected);
                assert!(keys(&mut b, bit, [0; 6]).is_empty());
                assert!(keys(&mut b, 0, [0; 6]).is_empty());
                for i in (0..3).rev() {
                    b.feedback([ch, SLOT + i, 0]);
                }
                assert_eq!(b.perf.saved_fx[d], mask);
                assert_eq!(b.frame()[30 * d], if mask == 0 { 0 } else { lit(1) });
                assert_eq!(keys(&mut b, bit, [0; 6]), expected);
                assert_eq!(b.perf.saved_fx, [0; 2]);
                for i in 0..3 {
                    if mask & (1 << i) != 0 {
                        b.feedback([ch, SLOT + i, 127]);
                    }
                }
                assert_eq!(b.frame()[30 * d], if mask == 0 { 0 } else { lit(3) });
            }
        }
    }
    #[test]
    fn shift_clears_active_or_saved_and_never_restores() {
        for suspended in [false, true] {
            let mut b = ready();
            b.feedback([0x93, 51, 127]);
            let bit = 1 << 30;
            let pair = [[0x9c, 51, 127], [0x8c, 51, 0]];
            if suspended {
                assert_eq!(keys(&mut b, bit, [0; 6]), pair);
                keys(&mut b, 0, [0; 6]);
                b.feedback([0x93, 51, 0]);
            }
            let tx = keys(&mut b, bit | (1 << 42), [0; 6]);
            if suspended {
                assert!(tx.is_empty());
            } else {
                assert_eq!(tx, pair);
            }
            b.feedback([0x93, 51, 0]);
            assert_eq!(b.perf.saved_fx, [0; 2]);
            assert_eq!(b.frame()[30], 0);
            keys(&mut b, 0, [0; 6]);
            assert!(keys(&mut b, bit, [0; 6]).is_empty());
        }
    }
    #[test]
    fn quick_restore_and_manual_changes() {
        let mut b = ready();
        b.feedback([0x92, 52, 127]);
        let pair = [[0x9b, 52, 127], [0x8b, 52, 0]];
        for _ in 0..2 {
            assert_eq!(keys(&mut b, 1, [0; 6]), pair);
            keys(&mut b, 0, [0; 6]);
        }
        b.feedback([0x92, 52, 0]);
        b.feedback([0x92, 52, 127]);
        assert_eq!(b.perf.saved_fx, [0; 2]);
        assert_eq!(keys(&mut b, 1, [0; 6]), pair);
        b.feedback([0x92, 52, 0]);
        b.feedback([0x92, 51, 127]);
        assert_eq!(b.perf.saved_fx, [0; 2]);
        keys(&mut b, 0, [0; 6]);
        assert_eq!(keys(&mut b, 1, [0; 6]), [[0x9b, 51, 127], [0x8b, 51, 0]]);
        b.feedback([0x92, 51, 0]);
        keys(&mut b, 1 << 1, [0; 6]);
        assert_eq!(b.perf.saved_fx, [0; 2]);
    }
    #[test]
    fn assignment_and_two_buttons_keep_one_memory_per_deck() {
        let mut b = ready();
        assert!(keys(&mut b, 1, [0; 6]).is_empty());
        b.feedback([0x92, 50, 127]);
        b.feedback([0x93, 51, 127]);
        keys(&mut b, 1 << 61, [0; 6]); // both units now control A
        let pair = [[0x9b, 50, 127], [0x8b, 50, 0]];
        assert_eq!(keys(&mut b, 1 | (1 << 30), [0; 6]), pair);
        b.feedback([0x92, 50, 0]);
        assert_eq!(b.perf.saved_fx, [1, 0]);
        assert_eq!([b.frame()[0], b.frame()[30]], [lit(1); 2]);
        keys(&mut b, 1 << 64, [0; 6]);
        assert_eq!([b.frame()[0], b.frame()[30]], [lit(3), lit(1)]);
        assert_eq!(keys(&mut b, 1 << 30, [0; 6]), pair);
        assert_eq!(b.perf.saved_fx, [0; 2]);
        b.feedback([0x92, 113, 0]);
        assert!(!b.perf.profile);
    }
    #[test]
    fn volume_startup_and_crossing() {
        let mut b = ready();
        let mut v = [0; 26];
        for i in 0..3 {
            b.feedback([0xb2, 56 + i, 64]);
        }
        assert!(analog(&mut b, &v).is_empty());
        v[18..=20].fill(1234);
        assert!(analog(&mut b, &v).is_empty());
        v[18..=20].fill(2047);
        assert_eq!(
            analog(&mut b, &v),
            [[0xbb, 56, 64], [0xbb, 57, 64], [0xbb, 58, 64]]
        );
        v[20] = 0;
        assert_eq!(analog(&mut b, &v), [[0xbb, 58, 0]]);
        b.feedback([0x92, 113, 127]);
        v[18..=20].fill(4095);
        assert!(analog(&mut b, &v).is_empty());
        assert!(keys(&mut b, (1 << 73) | (1 << 15) | 1, [0; 6]).is_empty());
        assert!(keys(&mut b, 0, [0; 6]).is_empty());
        assert!(!b.perf.profile && b.browse.profile);
    }
}
