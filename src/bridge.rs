use crate::lights::{lit, Image, DARK};
pub const NAMES: [&str; 4] = ["A PLAY", "A CUE", "B PLAY", "B CUE"];
const BUTTON: [u32; 4] = [29, 28, 59, 58];
pub fn msg(i: usize, on: bool) -> [u8; 3] {
    [
        (if on { 0x90 } else { 0x80 }) | (i / 2) as u8,
        (BUTTON[i] % 30) as u8,
        if on { 127 } else { 0 },
    ]
}
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Bridge {
    pub bottom: crate::aurora::Bottom,
    pub perf: crate::performance::Performance,
    pub browse: crate::browse::Browse,
    pub fx: crate::fx::MixerFx,
    pub loop_profile: bool,
    pub loop_active: [Option<bool>; 2],
    pub(crate) encoders: Option<[u8; 6]>,
    pub(crate) loop_held: [[Option<u8>; 2]; 2],
    pub loop_steps: [[u64; 4]; 2],
    pub loop_presses: [[u64; 4]; 2],
    pub loop_rx: [u64; 2],
    pub(crate) move_interval: [Option<u8>; 2],
    pub(crate) move_saved: [Option<u8>; 2],
    pub move_rx: [u64; 2],
    pub flux_profile: bool,
    pub flux_down: [[bool; 2]; 2],
    pub flux_led: [[Option<bool>; 2]; 2],
    pub flux_tx: [[u64; 2]; 2],
    pub flux_rx: [[u64; 2]; 2],
    pub master: [Option<u8>; 2],
    pub clip_on: bool,
    pub clip_test: bool,
    pub peak: crate::master::Peak,
    pub eq_profile: bool,
    pub knobs: [[Option<u16>; 4]; 2],
    pub knob_feedback: [[Option<u8>; 4]; 2],
    pub(crate) knob_anchor: [[Option<u16>; 4]; 2],
    pub(crate) knob_started: [[bool; 4]; 2],
    pub knob_tx: [[u64; 4]; 2],
    pub knob_rx: [[u64; 4]; 2],
    pub pro_profile: bool,
    pub meters: [u8; 2],
    pub osc_live: bool,
    pub osc_error: String,
    pub osc_rx: [u64; 2],
    pub db10: [Option<i16>; 2],
    pub sync_led: [Option<bool>; 2],
    pub sync_down: [bool; 2],
    pub sync_hits: [u32; 2],
    pub stems_mode: [bool; 2],
    pub stems: [[Option<bool>; 8]; 2],
    pub stem_tx: [u32; 2],
    pub clear_tx: [u32; 2],
    pub(crate) pad_note: [[Option<u8>; 8]; 2],
    pub(crate) shift_ready: [bool; 2],
    pub rgb_profile: bool,
    pub mix_profile: bool,
    pub sliders: [Option<u16>; 5],
    pub(crate) anchor: [Option<u16>; 5],
    pub(crate) picked: [bool; 5],
    pub slider_tx: [u64; 5],
    pub pads: [[Option<u8>; 8]; 2],
    pub cue_profile: bool,
    pub sampler_profile: bool,
    pub roll_profile: bool,
    pub roll_mode: [bool; 2],
    pub roll_on: [[bool; 8]; 2],
    pub roll_hits: [u64; 2],
    pub sampler_mode: [bool; 2],
    pub sample_on: [[bool; 8]; 2],
    pub sample_hits: [u64; 2],
    pub cue_second: [bool; 2],
    pub cue_page_reply: [Option<bool>; 2],
    pub(crate) other_pads: [[Option<u8>; 8]; 2],
    pub pad_down: [[bool; 8]; 2],
    pub pad_hits: [u8; 2],
    pub pad_rx: [u64; 2],
    pub jog_profile: bool,
    pub jogs: [crate::jog::Wheel; 2],
    last: Option<u128>,
    pub down: [bool; 4],
    pub led: [Option<bool>; 4],
    pub tx: u64,
    pub rx: u64,
    pub pressed: [u32; 4],
    pub received: [u32; 4],
    pub hz: u32,
    pub linked: bool,
    pub port: bool,
    pub error: String,
    pub last_out: String,
    pub last_in: String,
}
impl Bridge {
    // Fresh HID seed after detach. Keep all djay feedback and the current bank.
    pub fn reset_input(&mut self) {
        self.last = None;
        self.encoders = None;
        self.shift_ready = [false; 2];
        self.down = [false; 4];
        self.anchor = [None; 5];
        self.picked = [false; 5];
        self.knob_anchor = [[None; 4]; 2];
        self.knob_started = [[false; 4]; 2];
        self.sync_down = [false; 2];
        self.flux_down = [[false; 2]; 2];
        self.loop_held = [[None; 2]; 2];
        self.pad_note = [[None; 8]; 2];
        self.pad_down = [[false; 8]; 2];
        for w in &mut self.jogs {
            let vinyl = w.vinyl;
            *w = Default::default();
            w.vinyl = vinyl;
        }
        self.perf.reset_input();
        self.fx.reset_input();
        self.browse.reset_input();
        self.hz = 0;
        self.linked = false;
    }

    pub fn input(
        &mut self,
        bits: u128,
        mut send: impl FnMut([u8; 3]) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        let prior = self.last.replace(bits);
        for d in 0..2 {
            let tx = &mut self.tx;
            self.jogs[d].keys(d, bits, prior, self.jog_profile, |m| {
                send(m)?;
                *tx += 1;
                Ok(())
            })?;
        }
        let Some(old) = prior else {
            return Ok(());
        };
        self.performance_keys(bits, old, &mut send)?;
        self.loop_keys(bits, old, &mut send)?;
        self.browse_keys(bits, old, &mut send)?;
        self.fx_keys(bits, old, &mut send)?;
        self.flux_keys(bits, old, &mut send)?;
        self.pro_keys(bits, old, &mut send)?;
        self.pad_input(bits, old, &mut send)?;
        for (i, key) in BUTTON.iter().enumerate() {
            let mask = 1u128 << key;
            if (old ^ bits) & mask == 0 {
                continue;
            }
            let on = bits & mask != 0;
            if on == self.down[i] {
                continue;
            }
            send(msg(i, on))?;
            self.down[i] = on;
            self.tx += 1;
            if on {
                self.pressed[i] += 1
            }
            self.last_out = format!(
                "{}   ·   {}",
                NAMES[i],
                if on {
                    "нажата"
                } else {
                    "отпущена"
                }
            );
        }
        Ok(())
    }
    pub fn rotation(
        &mut self,
        pos: [u32; 2],
        mut send: impl FnMut([u8; 3]) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        for d in 0..2 {
            let tx = &mut self.tx;
            self.jogs[d].rotate(d, pos[d], self.jog_profile, |m| {
                send(m)?;
                *tx += 1;
                Ok(())
            })?;
        }
        Ok(())
    }
    pub fn release_jogs(
        &mut self,
        mut send: impl FnMut([u8; 3]) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        for d in 0..2 {
            for n in 33..=35 {
                send([0x80 + d as u8, n, 0])?;
                self.tx += 1;
            }
            self.jogs[d].scratch = false;
        }
        Ok(())
    }
    pub fn feedback(&mut self, [status, n, v]: [u8; 3]) {
        if matches!(status, 0x86 | 0x87 | 0x96 | 0x97) && (48..=55).contains(&n) && v <= 127 {
            let d = usize::from(status & 1);
            self.roll_on[d][usize::from(n - 48)] = status >> 4 == 9 && v > 0;
            self.rx += 1;
            return;
        }
        if matches!(status, 0x86 | 0x87 | 0x96 | 0x97) && (40..=47).contains(&n) && v <= 127 {
            let d = usize::from(status & 1);
            self.sample_on[d][usize::from(n - 40)] = status >> 4 == 9 && v > 0;
            self.rx += 1;
            return;
        }
        if self.perf.reply(status, n, v) {
            self.rx += 1;
            return;
        }
        if status == 0xb0 && matches!(n, 64 | 65) && v <= 127 {
            self.master_event(usize::from(n - 64), v, std::time::Instant::now());
            return;
        }
        if matches!(status, 0xb2 | 0xb3) && v <= 127 {
            if n == 36 {
                self.fx_reply(status & 15, n, v);
                return;
            }
            self.eq_reply(status & 15, n, v);
            return;
        }
        if !matches!(status, 0x82..=0x85|0x92..=0x95|0x88..=0x8f | 0x98..=0x9f) || v > 127 {
            return;
        }
        let channel = status & 15;
        let active = status >> 4 == 9 && v > 0;
        if (channel == 2 && (84..=89).contains(&n)) || (matches!(channel, 2 | 3) && n == 90) {
            self.browse.reply(channel, n, active);
            self.rx += 1;
            return;
        }
        if matches!(channel, 2 | 3) && (40..=45).contains(&n) {
            self.fx_reply(channel, n, if active { v } else { 0 });
            return;
        }
        if matches!(channel, 2 | 3) && (64..=76).contains(&n) {
            self.move_feedback(usize::from(channel & 1), n, active);
            return;
        }
        if matches!(channel, 2 | 3) && n == 32 {
            self.select_profile(channel);
            self.loop_feedback(usize::from(channel & 1), active);
            return;
        }
        if matches!(channel, 2 | 3) && matches!(n, 8 | 9) {
            self.select_profile(channel);
            self.flux_feedback(usize::from(channel & 1), usize::from(n - 8), active);
            return;
        }
        if matches!(channel, 2..=5) && matches!(n, 13 | 16..=23) {
            self.select_profile(channel);
            self.pro_feedback((channel & 1) as usize, n, active);
            return;
        }
        if matches!(channel, 2 | 3) && n == 91 {
            self.select_profile(channel);
            self.cue_page_reply[(channel & 1) as usize] = Some(active);
            self.rx += 1;
            return;
        }
        if matches!(channel, 2 | 3) && (54..=61).contains(&n) {
            self.select_profile(channel);
            self.pad_feedback(
                (channel & 1) as usize,
                (n - 54 + 8) as usize,
                if active { v } else { 0 },
            );
            return;
        }
        if n < 8 && matches!(channel, 2..=5 | 8 | 9 | 14 | 15) {
            self.select_profile(channel);
            self.pad_feedback(
                (channel & 1) as usize,
                n as usize,
                if active { v } else { 0 },
            );
            return;
        }
        // Custom FX uses 110/111, original Mixer FX 108/109, Loop 100/101 and Flux 92/93. The command notes
        // stay at 28/29 so all previous profiles can still be selected.
        let n = match n {
            108..=123 if matches!(channel, 2 | 3) => {
                if self.roll_profile && n < 122 {
                    self.reset_roll();
                }
                self.roll_profile = n >= 122;
                if self.sampler_profile && n < 120 {
                    self.reset_sampler();
                }
                self.sampler_profile = n >= 120;
                if self.cue_profile && n < 118 {
                    self.reset_cue_banks();
                }
                self.cue_profile = n >= 118;
                if self.perf.mst_profile && n < 116 {
                    self.perf.tempo_held = [0; 2];
                    self.perf.master = [None; 2];
                }
                self.perf.mst_profile = n >= 116;
                if n >= 114 {
                    self.perf.profile = true;
                } else {
                    self.perf.disconnect();
                }
                if n >= 112 {
                    self.browse.profile = true;
                } else {
                    self.browse.disconnect();
                }
                self.fx.profile = true;
                self.fx.custom = n >= 110;
                self.loop_profile = true;
                self.flux_profile = true;
                28 + (n & 1)
            }
            100 | 101 if matches!(channel, 2 | 3) => {
                self.perf.disconnect();
                self.browse.disconnect();
                self.fx.disconnect();
                self.loop_profile = true;
                self.flux_profile = true;
                n - 72
            }
            92 | 93 if matches!(channel, 2 | 3) => {
                self.clear_loop_profile();
                self.flux_profile = true;
                n - 64
            }
            28 | 29 => {
                self.clear_flux_profile();
                n
            }
            _ => return,
        };
        self.select_profile(channel);
        let i = 2 * (status as usize & 1) + (29 - n) as usize;
        self.led[i] = Some(active);
        self.rx += 1;
        self.received[i] += 1;
        self.last_in = format!("{}   ·   {}", NAMES[i], if active { "вкл" } else { "выкл" });
    }
    pub fn frame(&self) -> Image {
        let mut f = DARK;
        if self.clip_on || self.clip_test {
            f[86] = lit(1); // MX2 red, both master peaks and lamp test
        }
        self.pad_lights(&mut f);
        self.pro_lights(&mut f);
        self.flux_lights(&mut f);
        self.fx.lights(&mut f);
        self.browse.lights(&mut f);
        self.perf.lights(&mut f);
        for i in 0..4 {
            let hue = if i % 2 == 0 { 7 } else { 3 };
            f[BUTTON[i] as usize] = if self.led[i] == Some(true) {
                lit(hue)
            } else {
                4 * hue
            };
        }
        for d in 0..2 {
            let at = 74 + d * 6;

            if self.jog_profile {
                let i = 10 + d * 30;
                f[i] = if self.jogs[d].vinyl { lit(11) } else { 44 };
                f[i + 1] = if !self.jogs[d].vinyl { lit(11) } else { 44 };
            }
            f[at..at + 6].fill(crate::aurora::BLUE);
            if self.loop_active[d] == Some(true) {
                // Initial frame before the animated LOOP is available.
                f[at] = lit(7);
                f[at + 5] = lit(7);
            }
        }
        if let Some(strip) = self.bottom.pixels {
            f[74..86].copy_from_slice(&strip);
        }
        f
    }
    pub fn report(&self) -> String {
        let mut out=format!("MX2 Bridge | port={} hid={} hz={} jog_profile={}\nTX={} RX={}\npress={:?} feedback={:?} led={:?}\nlast_tx={} last_rx={}\nerror={}\n",self.port,self.linked,self.hz,self.jog_profile,self.tx,self.rx,self.pressed,self.received,self.led,self.last_out,self.last_in,self.error);
        for (i, w) in self.jogs.iter().enumerate() {
            out.push_str(&format!("{} mode={} touch={} shift={} scratch={} ticks={} touches={} bend/scratch/seek={:?}\n",["A","B"][i],if w.vinyl{"TT"}else{"JOG"},w.touch,w.shift,w.scratch,w.ticks,w.touches,w.moves));
        }
        out.push_str(&format!("mix_profile={} raw[A,B,X,TA,TB]={:?} slider_tx={:?}\npad_press[A,B]={:08b},{:08b} pad_rx={:?} pads={:?} down={:?}\n",self.mix_profile,self.sliders,self.slider_tx,self.pad_hits[0],self.pad_hits[1],self.pad_rx,self.pads,self.pad_down));
        let frame = self.frame();
        out.push_str(&format!(
            "rgb_profile={} colors={:?} fallback={} led_pads={:?} {:?}\n",
            self.rgb_profile,
            self.colors(),
            self.fallback_colors(),
            &frame[20..28],
            &frame[50..58]
        ));
        out.push_str(&format!("pro_profile={} sync={:?} sync_hits={:?} stems_mode={:?} stems={:?} stem_tx={:?} clear_tx={:?}\nOSC live={} rx={:?} dB_x10={:?} meters={:?} error={}\n",self.pro_profile,self.sync_led,self.sync_hits,self.stems_mode,self.stems,self.stem_tx,self.clear_tx,self.osc_live,self.osc_rx,self.db10,self.meters,self.osc_error));
        out.push_str(&format!("eq_profile={} raw[GAIN,HIGH,MID,LOW]={:?} knob_tx={:?}\nknob_feedback={:?} knob_rx={:?} stems_led={:?} sync_led={:?}\n",self.eq_profile,self.knobs,self.knob_tx,self.knob_feedback,self.knob_rx,[frame[17],frame[47]],[frame[13],frame[43]]));
        out.push_str(&format!("master_LR={:?} master_rx={:?} maximum={:?} hit127={:?} clip={} test={} hid86={} writes[on,off]={:?}\n",self.master,self.peak.received,self.peak.maxima,self.peak.full_scale,self.clip_on,self.clip_test,frame[86],self.peak.writes));
        out.push_str(&format!("flux_profile={} [FLX,REV] down={:?} state={:?} tx={:?} rx={:?} led_A={:?} led_B={:?}\n",self.flux_profile,self.flux_down,self.flux_led,self.flux_tx,self.flux_rx,&frame[8..10],&frame[38..40]));
        out.push_str(&format!("loop_profile={} active={:?} rx={:?} [MOVE,LOOP,SHIFT+MOVE,SHIFT+LOOP] steps={:?} press={:?} held={:?}\n",self.loop_profile,self.loop_active,self.loop_rx,self.loop_steps,self.loop_presses,self.loop_held));
        out.push_str(&format!(
            "move_step={:?} move_rx={:?}\n",
            [self.move_label(0), self.move_label(1)],
            self.move_rx
        ));
        out.push_str(&self.fx.report());
        out.push_str(&self.browse.report());
        out.push_str(&self.perf.report());
        out.push_str(&format!(
            "roll={} mode={:?} hits={:?} active={:?} buttons={:?}\n",
            self.roll_profile,
            self.roll_mode,
            self.roll_hits,
            self.roll_on,
            [frame[19], frame[49]]
        ));
        out.push_str(&format!(
            "sampler={} mode={:?} hits={:?} playing={:?}\n",
            self.sampler_profile, self.sampler_mode, self.sample_hits, self.sample_on
        ));
        out.push_str(&format!(
            "cue_profile={} second={:?} page_reply={:?} other_pads={:?}\n",
            self.cue_profile, self.cue_second, self.cue_page_reply, self.other_pads
        ));
        out.push_str(&format!(
            "bottom=Blue leds={:?} phase_x1000={:?} beat={:?} bpm={:?} remaining_s={:?} warning={:?}\n",
            &frame[74..86],
            self.bottom.phase,
            self.bottom.beat,
            self.bottom.bpm,
            self.bottom.left,
            self.bottom.warning
        ));
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jog_controls_are_gated_by_profile_and_isolated() {
        let mut b = Bridge::default();
        let mut data = vec![];
        let mut tx = |m| {
            data.push(m);
            Ok(())
        };
        b.input(0, &mut tx).unwrap();
        b.rotation([200, 300], &mut tx).unwrap();
        b.feedback([0x9a, 29, 127]);
        b.rotation([201, 301], &mut tx).unwrap();
        assert!(!b.jog_profile);
        b.feedback([0x9d, 28, 0]);
        assert!(b.jog_profile);
        b.input(1 << 80, &mut tx).unwrap();
        b.rotation([202, 299], &mut tx).unwrap();
        b.input(0, &mut tx).unwrap();
        b.rotation([203, 299], &mut tx).unwrap();
        assert_eq!(
            data,
            [
                [0x90, 33, 127],
                [0xb0, 19, 65],
                [0xb1, 20, 62],
                [0x80, 33, 0],
                [0xb0, 20, 65]
            ]
        );
        assert_eq!(b.tx, 5);
    }
    #[test]
    fn no_startup_or_duplicate_commands() {
        let mut b = Bridge::default();
        let mut events = vec![];
        for bits in [
            (1 << 28),
            0,
            1 << 12,
            1 << 29,
            1 << 29,
            (1 << 29) | (1 << 58),
            1 << 58,
            0,
        ] {
            b.input(bits, |m| {
                events.push(m);
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(
            events,
            [
                [0x90, 29, 127],
                [0x91, 28, 127],
                [0x80, 29, 0],
                [0x81, 28, 0]
            ]
        );
        assert_eq!(b.pressed, [1, 0, 0, 1]);
        assert_eq!(b.led, [None; 4]);
    }
    #[test]
    fn lights_follow_only_matching_feedback() {
        let mut b = Bridge::default();
        let start = b.frame();
        for i in 0..4 {
            let mut m = msg(i, true);
            b.feedback(m);
            assert_eq!(b.frame(), start);
            m[0] += 10;
            b.feedback(m);
            assert_eq!(b.led[i], Some(true));
            assert_ne!(b.frame(), start);
            m[0] -= 16;
            b.feedback(m);
            assert_eq!(b.led[i], Some(false));
            assert_eq!(b.frame(), start);
        }
        b.feedback([0x9b, 29, 127]);
        b.feedback([0x9b, 29, 0]);
        assert_eq!(b.led[2], Some(false));
        b.feedback([0xba, 29, 127]);
        b.feedback([0x9a, 30, 127]);
        assert_eq!(b.rx, 10);
    }
}
#[cfg(test)]
mod reconnect_tests {
    use super::*;
    #[test]
    fn no_replay_or_pickup_jump_on_new_hid_seed() {
        let mut s = Bridge::default();
        s.feedback([0x92, 123, 127]);
        s.feedback([0x93, 122, 127]);
        s.feedback([0x92, 0, 66]);
        s.controls(0, [0; 6], |_| Ok(())).unwrap();
        s.analog(&[10; 26], |_| Ok(())).unwrap();
        s.rotation([10, 20], |_| Ok(())).unwrap();
        s.controls(1 << 20, [0; 6], |_| Ok(())).unwrap();
        s.release_pads(|_| Ok(())).unwrap();
        s.reset_input();
        assert!(s.roll_profile && s.perf.mst_profile);
        assert_eq!(s.pads[0][0], Some(66));
        s.controls((1 << 20) | (1 << 74) | (1 << 80), [9; 6], |m| {
            panic!("{m:?}")
        })
        .unwrap();
        s.analog(&[4000; 26], |m| panic!("{m:?}")).unwrap();
        s.rotation([30000, 20000], |m| panic!("{m:?}")).unwrap();
        s.controls(0, [9; 6], |m| panic!("{m:?}")).unwrap();
    }
}
