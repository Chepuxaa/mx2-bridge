//! Both encoders share the djay library. Only LOAD targets a deck.
//! Use isPlaying, never the blinking playPause LED, to guard track replacement.
use crate::{
    bridge::Bridge,
    decode::encoder_delta,
    lights::{lit, Image},
};
use std::io;

const LOAD: u8 = 80;
const FIND: u8 = 82;
const PLAYLISTS: u8 = 83;
const PREP: u8 = 84;
const QUEUE: u8 = 85;
const PREVIEW: u8 = 86;
const VIEW: u8 = 87;
const SOURCES: u8 = 88;
const TRACKS: u8 = 89;
const BACK: u8 = 90;
const HUES: [u8; 4] = [11, 3, 7, 18];

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Browse {
    pub profile: bool,
    pub playing: [Option<bool>; 2],
    state: [Option<bool>; 6],
    held: [u8; 2],
    tree: [bool; 2],
    preview_tap: [bool; 2],
    turns: [[u64; 3]; 2],
    actions: [u64; 11],
    blocked: [u64; 2],
    last: &'static str,
}
impl Browse {
    // Fresh HID seed after detach. Keep all djay feedback and the current bank.
    pub(crate) fn reset_input(&mut self) {
        self.held = [0; 2];
        self.preview_tap = [false; 2];
        self.tree = [false; 2];
    }

    pub fn status(&self) -> &'static str {
        if self.tree.contains(&true) {
            "BROWSE · Плейлисты"
        } else if self.last.is_empty() {
            "BROWSE · Библиотека"
        } else {
            self.last
        }
    }
    pub(crate) fn disconnect(&mut self) {
        if self.profile {
            *self = Self::default();
        }
    }
    pub(crate) fn reply(&mut self, ch: u8, n: u8, on: bool) {
        if n == 90 {
            self.playing[usize::from(ch & 1)] = Some(on);
        } else {
            self.state[usize::from(n - PREP)] = Some(on);
        }
    }
    pub(crate) fn lights(&self, f: &mut Image) {
        if !self.profile {
            return;
        }
        for d in 0..2 {
            let feedback = [self.state[4], self.state[0], self.state[2], self.state[3]];
            for k in 0..4 {
                let active = self.held[d] & (1 << k) != 0 || feedback[k] == Some(true);
                f[4 + d * 30 + k] = if active { lit(HUES[k]) } else { 4 * HUES[k] };
            }
        }
    }
    pub(crate) fn report(&self) -> String {
        format!("browse={} playing={:?} [mark,queue,preview,view,sources,tracks]={:?} turns[tracks,lists,seek]={:?} actions[loadA,loadB,find,lists,prep,queue,preview,view,sources,tracks,back]={:?} blocked={:?} last={}\n",
            self.profile,self.playing,self.state,self.turns,self.actions,self.blocked,self.last)
    }
}
impl Bridge {
    fn library_action(
        &mut self,
        n: u8,
        label: &'static str,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        send([0x9a, n, 127])?;
        self.tx += 1;
        send([0x8a, n, 0])?;
        self.tx += 1;
        self.browse.actions[usize::from(n - LOAD)] += 1;
        self.browse.last = label;
        self.last_out = label.into();
        Ok(())
    }
    pub(crate) fn browse_keys(
        &mut self,
        bits: u128,
        old: u128,
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        if !self.browse.profile {
            return Ok(());
        }
        let tree_before = self.browse.tree.contains(&true);
        for d in 0..2 {
            if !self.jogs[d].shift {
                self.browse.tree[d] = false;
            }
        }
        if tree_before && !self.browse.tree.contains(&true) {
            self.library_action(TRACKS, "BROWSE · Треки", &mut send)?;
        }
        for d in 0..2 {
            let offset = 30 * d + 4;
            let down = ((bits >> offset) & 15) as u8;
            let was = ((old >> offset) & 15) as u8;
            let fresh = down & !was;
            self.browse.held[d] = down;
            let shift = self.jogs[d].shift;
            if fresh & 1 != 0 {
                if shift {
                    self.library_action(BACK, "Назад", &mut send)?;
                } else {
                    self.library_action(PLAYLISTS, "Поиск плейлистов", &mut send)?;
                }
            }
            if fresh & 2 != 0 {
                if shift {
                    self.library_action(QUEUE, "Очередь", &mut send)?;
                } else {
                    self.library_action(PREP, "Метка в очереди", &mut send)?;
                }
            }
            // A tap toggles preview. Holding the key and turning the encoder
            // scrubs the existing preview without stopping it on release.
            if fresh & 4 != 0 {
                self.browse.preview_tap[d] = true;
            }
            if was & 4 != 0 && down & 4 == 0 && std::mem::take(&mut self.browse.preview_tap[d]) {
                self.library_action(PREVIEW, "Предпрослушка", &mut send)?;
            }
            if fresh & 8 != 0 {
                if shift {
                    self.library_action(TRACKS, "BROWSE · Треки", &mut send)?;
                } else {
                    self.library_action(VIEW, "Вид библиотеки", &mut send)?;
                }
            }
            let push = 1u128 << (74 + 3 * d);
            if bits & !old & push == 0 {
                continue;
            }
            // Suppress a load if a modifier was released in the press report.
            if down != 0 || was != 0 || self.browse.tree.contains(&true) || tree_before {
                continue;
            }
            if shift {
                self.library_action(FIND, "Поиск трека", &mut send)?;
            } else if old & (1u128 << (12 + 30 * d)) == 0 {
                // focusTracks is safe during playback. Never fall through to
                // LOAD on that press, even if playback ends while held.
                match self.browse.playing[d] {
                    Some(false) if self.browse.state[usize::from(SOURCES - PREP)] != Some(true) => {
                        self.library_action(
                            LOAD + d as u8,
                            ["Загрузка на A", "Загрузка на B"][d],
                            &mut send,
                        )?
                    }
                    Some(_) => self.library_action(TRACKS, "BROWSE · Треки", &mut send)?,
                    None => {
                        self.browse.blocked[d] += 1;
                        self.browse.last = "Жду статус деки";
                    }
                }
            }
        }
        Ok(())
    }
    pub(crate) fn browse_turn(
        &mut self,
        bits: u128,
        now: [u8; 6],
        old: [u8; 6],
        mut send: impl FnMut([u8; 3]) -> io::Result<()>,
    ) -> io::Result<()> {
        if !self.browse.profile {
            return Ok(());
        }
        for d in 0..2 {
            let delta = encoder_delta(now[3 * d], old[3 * d]);
            if delta == 0 || delta.abs() >= 8 || bits & (1u128 << (74 + 3 * d)) != 0 {
                continue;
            }
            let seek = self.browse.held[d] & 4 != 0;
            // Invert list navigation only. Preview still follows the timeline.
            let delta = if seek { delta } else { -delta };
            let (cc, kind, title) = if seek {
                self.browse.preview_tap[d] = false;
                (21, 2, "Промотка превью")
            } else if self.jogs[d].shift {
                if !self.browse.tree.contains(&true) {
                    self.library_action(SOURCES, "BROWSE · Плейлисты", &mut send)?;
                }
                self.browse.tree[d] = true;
                (16, 1, "BROWSE · Плейлисты")
            } else {
                (16, 0, "BROWSE · Список")
            };
            for _ in 0..delta.unsigned_abs() {
                send([0xba, cc, if delta > 0 { 65 } else { 63 }])?;
                self.tx += 1;
                self.browse.turns[d][kind] += 1;
            }
            self.browse.last = title;
            self.last_out = format!("{} {} {:+}", ["A", "B"][d], title, delta);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn drive(b: &mut Bridge, bits: u128, pos: [u8; 2]) -> Vec<[u8; 3]> {
        let mut out = vec![];
        b.controls(bits, [pos[0], 0, 0, pos[1], 0, 0], |m| {
            out.push(m);
            Ok(())
        })
        .unwrap();
        out
    }
    fn init() -> Bridge {
        let mut b = Bridge::default();
        b.feedback([0x92, 113, 127]);
        b.feedback([0x93, 112, 0]);
        assert!(b.browse.profile && b.fx.custom && b.loop_profile && b.eq_profile);
        assert_eq!(b.led, [Some(true), None, None, Some(false)]);
        assert!(drive(&mut b, 0, [0, 0]).is_empty());
        b
    }
    fn pair(n: u8) -> [[u8; 3]; 2] {
        [[0x9a, n, 127], [0x8a, n, 0]]
    }
    #[test]
    fn loading_needs_an_explicit_stopped_feedback_independent_of_blink() {
        let mut b = init();
        for d in 0..2 {
            let push = 1u128 << (74 + 3 * d);
            assert!(drive(&mut b, push, [0, 0]).is_empty());
            drive(&mut b, 0, [0, 0]);
            b.feedback([0x92 + d, 90, 127]);
            b.feedback([0x92 + d, 113, 0]);
            assert_eq!(drive(&mut b, push, [0, 0]), pair(TRACKS));
            assert_eq!(b.browse.blocked[d as usize], 1);
            b.feedback([0x92 + d, 90, 0]);
            assert!(drive(&mut b, push, [0, 0]).is_empty());
            drive(&mut b, 0, [0, 0]);
            b.feedback([0x92, SOURCES, 127]);
            assert_eq!(drive(&mut b, push, [0, 0]), pair(TRACKS));
            b.feedback([0x92, SOURCES, 0]);
            drive(&mut b, 0, [0, 0]);
            b.feedback([0x82 + d, 90, 127]);
            b.feedback([0x92 + d, 113, 127]);
            assert_eq!(drive(&mut b, push, [0, 0]), pair(80 + d));
            assert!(drive(&mut b, push, [0, 0]).is_empty());
            assert!(drive(&mut b, 0, [0, 0]).is_empty());
        }
    }
    #[test]
    fn both_sides_step_search_and_leave_tree_without_loading() {
        let mut b = init();
        b.feedback([0x92, 90, 0]);
        b.feedback([0x93, 90, 0]);
        assert_eq!(
            drive(&mut b, 0, [15, 2]),
            [[0xba, 16, 65], [0xba, 16, 63], [0xba, 16, 63]]
        );
        for d in 0..2 {
            let shift = 1u128 << (12 + 30 * d);
            let push = 1u128 << (74 + 3 * d);
            assert_eq!(drive(&mut b, shift | push, [15, 2]), pair(FIND));
            assert!(drive(&mut b, push, [15, 2]).is_empty());
            drive(&mut b, 0, [15, 2]);
            let mut next = [15, 2];
            next[d] = (next[d] + 1) % 16;
            assert_eq!(
                drive(&mut b, shift, next),
                [[0x9a, 88, 127], [0x8a, 88, 0], [0xba, 16, 63]]
            );
            assert_eq!(drive(&mut b, shift, [15, 2]), [[0xba, 16, 65]]);
            assert_eq!(drive(&mut b, push, [15, 2]), pair(TRACKS));
            drive(&mut b, 0, [15, 2]);
        }
        assert_eq!(&b.browse.actions[..2], &[0, 0]);
    }
    #[test]
    fn preview_tap_is_distinct_from_seeking_and_does_not_load() {
        let mut b = init();
        for d in 0..2 {
            let preview = 1u128 << (6 + d * 30);
            let mut pos = [0, 0];
            assert!(drive(&mut b, preview, pos).is_empty());
            assert_eq!(drive(&mut b, 0, pos), pair(PREVIEW));
            pos[d] = 1;
            assert_eq!(drive(&mut b, preview, pos), [[0xba, 21, 65]]);
            assert_eq!(drive(&mut b, preview, [0, 0]), [[0xba, 21, 63]]);
            assert!(drive(&mut b, 0, [0, 0]).is_empty());
        }
        assert_eq!(b.browse.turns, [[0, 0, 2]; 2]);
        assert_eq!(b.tx, 8);
    }
    #[test]
    fn shared_buttons_and_feedback_do_not_change_mixer_or_pads() {
        let mut b = init();
        let start = b.frame();
        for d in 0..2 {
            for (key, n, shifted) in [(4, 83, 90), (5, 84, 85), (7, 87, 89)] {
                let bit = 1u128 << (key + 30 * d);
                assert_eq!(drive(&mut b, bit, [0, 0]), pair(n));
                drive(&mut b, 0, [0, 0]);
                assert_eq!(
                    drive(&mut b, bit | (1u128 << (12 + 30 * d)), [0, 0]),
                    pair(shifted)
                );
                drive(&mut b, 0, [0, 0]);
            }
        }
        assert_eq!(b.frame(), start);
        for n in [84, 86, 87, 88] {
            b.feedback([0x92, n, 127]);
        }
        let mut expected = start;
        for offset in [4, 34] {
            expected[offset..offset + 4].copy_from_slice(&HUES.map(lit));
        }
        assert_eq!(b.frame(), expected);
    }
    #[test]
    fn no_load_when_seeding_or_switching_profile() {
        let mut b = Bridge::default();
        let held = (1 << 74) | (1 << 77) | (1 << 6);
        b.feedback([0x92, 113, 127]);
        b.feedback([0x92, 90, 0]);
        assert!(drive(&mut b, held, [7, 9]).is_empty());
        assert!(drive(&mut b, 0, [7, 9]).is_empty());
        b.feedback([0x92, 111, 127]);
        assert!(!b.browse.profile && b.fx.custom);
        assert!(drive(&mut b, held, [8, 10]).is_empty());
        b.feedback([0x92, 113, 127]);
        assert!(drive(&mut b, 0, [8, 10]).is_empty());
        assert!(drive(&mut b, 1 << 74, [8, 10]).is_empty());
    }
}
