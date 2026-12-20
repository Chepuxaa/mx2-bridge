use mx2_check::{
    loopback::Ump,
    midi::{ports, Midi},
};
use std::{
    io, thread,
    time::{Duration, Instant},
};
trait Input {
    fn next_msg(&mut self) -> Option<[u8; 3]>;
}
impl Input for Midi {
    fn next_msg(&mut self) -> Option<[u8; 3]> {
        self.poll()
    }
}
impl Input for Ump {
    fn next_msg(&mut self) -> Option<[u8; 3]> {
        self.poll()
    }
}
fn expect(m: &mut impl Input, msg: [u8; 3]) -> io::Result<()> {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(2) {
        if let Some(rx) = m.next_msg() {
            if rx == msg {
                return Ok(());
            } else {
                println!("other {rx:?}")
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
    Err(io::Error::other(format!("Timeout {msg:?}")))
}
fn main() -> io::Result<()> {
    println!("before {:?}", ports()?);
    let mut b = Ump::open(true)?;
    println!("created {:?}", ports()?);
    {
        let mut a = Midi::open("MX2 Verify A")?;
        let (ins, outs) = ports()?;
        assert!(!ins.iter().chain(outs.iter()).any(|s| s == "MX2 Verify B"));
        for i in [0u8, 1] {
            for note in [29, 28] {
                for st in [0x90, 0x80] {
                    let vel = if st == 0x90 { 127 } else { 0 };
                    let tx = [st | i, note, vel];
                    let rx = [st | (12 + i), note, vel];
                    b.send(tx)?;
                    expect(&mut a, tx)?;
                    a.send(rx)?;
                    expect(&mut b, rx)?;
                }
            }
        }
        println!("PASS 8 events each way");
        let mut engine = mx2_check::bridge::Bridge::default();
        engine.feedback([0x9c, 29, 0]);
        let mut transfer = |m| {
            b.send(m)?;
            expect(&mut a, m)
        };
        engine.input(0, &mut transfer)?;
        engine.rotation([500, 800], &mut transfer)?;
        engine.rotation([490, 801], &mut transfer)?;
        engine.input((1 << 80) | (1 << 81), &mut transfer)?;
        engine.rotation([580, 790], &mut transfer)?;
        engine.input((1 << 12) | (1 << 42), &mut transfer)?;
        engine.rotation([581, 792], &mut transfer)?;
        engine.input(0, &mut transfer)?;
        engine.release_jogs(&mut transfer)?;
        assert_eq!(engine.jogs[0].moves, [1, 2, 1]);
        assert_eq!(engine.jogs[1].moves, [1, 1, 1]);
        assert_eq!(engine.tx, 17);
        println!("PASS 17 jog messages with both decks on private test pair");
        engine.feedback([0x9e, 29, 0]);
        let start = engine.tx;
        let mut faders = [0; 26];
        engine.analog(&faders, &mut transfer)?;
        faders[21..].fill(4095);
        engine.analog(&faders, &mut transfer)?;
        faders[21..].fill(2048);
        engine.analog(&faders, &mut transfer)?;
        for i in [20, 50] {
            for p in 0..8 {
                engine.input(1u128 << (i + p), &mut transfer)?;
                engine.input(0, &mut transfer)?;
            }
        }
        assert_eq!(engine.tx - start, 47);
        for status in [0x9e, 0x9f] {
            for p in 0..8 {
                for value in [0, 20, 127] {
                    let msg = [status, p, value];
                    a.send(msg)?;
                    expect(&mut b, msg)?;
                    engine.feedback(msg);
                }
            }
        }
        assert_eq!(engine.pad_rx, [24, 24]);
        println!("PASS 15 fader, 32 pad messages and 48 pad LED replies on private test pair");
        for ch in [0x98, 0x99] {
            for pad in 0..8 {
                for value in (64..=97).chain([0]) {
                    let msg = [ch, pad, value];
                    a.send(msg)?;
                    expect(&mut b, msg)?;
                    engine.feedback(msg);
                    let d = (ch & 1) as usize;
                    assert_eq!(engine.swatch(d, pad as usize).is_some(), value != 0);
                    assert_eq!(engine.frame()[20 + 30 * d + pad as usize] != 0, value != 0);
                }
            }
        }
        assert_eq!(engine.colors(), [0, 0]);
        assert!(engine.rgb_profile && !engine.fallback_colors());
        println!("PASS 560 colour and off messages across both pad banks");
        // All of this runs on MX2 Verify A/B. No live port is opened.
        let mut pro = mx2_check::bridge::Bridge::default();
        for ch in [0x94, 0x95] {
            for n in (0..8).chain(16..24).chain([13, 28, 29]) {
                let msg = [ch, n, if n < 8 { 64 + n } else { 127 }];
                a.send(msg)?;
                expect(&mut b, msg)?;
                pro.feedback(msg);
            }
        }
        let mut transfer = |msg| {
            b.send(msg)?;
            expect(&mut a, msg)
        };
        pro.input(0, &mut transfer)?;
        for d in 0..2 {
            let mask = |bit: usize| 1u128 << (d * 30 + bit);
            let sh = mask(12);
            for k in [mask(13), 0, mask(17), 0] {
                pro.input(k, &mut transfer)?;
            }
            for p in 0..8 {
                pro.input(mask(20 + p), &mut transfer)?;
                pro.input(0, &mut transfer)?;
            }
            for k in [mask(16), 0, sh] {
                pro.input(k, &mut transfer)?;
            }
            for p in 0..8 {
                pro.input(sh | mask(20 + p), &mut transfer)?;
                pro.input(sh, &mut transfer)?;
            }
            pro.input(0, &mut transfer)?;
        }
        assert_eq!(pro.sync_hits, [1, 1]);
        assert_eq!(pro.stem_tx, [8, 8]);
        assert_eq!(pro.clear_tx, [8, 8]);
        assert_eq!(pro.tx, 84);
        assert_eq!(pro.rx, 38);
        println!("PASS 84 Pro messages and 38 feedback events on private pair");
        let mut eq = mx2_check::bridge::Bridge::default();
        let mut raw = [2047; 26];
        eq.analog(&raw, |_| panic!())?;
        for ch in [0xb2, 0xb3] {
            for cc in [32, 52, 53, 54] {
                let msg = [ch, cc, 64];
                a.send(msg)?;
                expect(&mut b, msg)?;
                eq.feedback(msg);
            }
        }
        for n in [0, 4095, 2047] {
            raw[8..12].fill(n);
            raw[13..17].fill(n);
            eq.analog(&raw, |m| {
                b.send(m)?;
                expect(&mut a, m)
            })?;
        }
        assert_eq!(eq.knob_feedback, [[Some(64); 4]; 2]);
        assert_eq!(eq.knob_tx, [[4; 4]; 2]);
        assert_eq!(eq.tx, 32);
        println!("PASS 32 GAIN/EQ messages, 8 returns and no unrelated commands");
        for side in [64, 65] {
            for value in [0, 64, 118, 124, 126, 127, 0] {
                let msg = [0xb0, side, value];
                a.send(msg)?;
                expect(&mut b, msg)?;
                eq.feedback(msg);
                assert_eq!(
                    eq.clip_on,
                    value == 127 || eq.peak.full_scale[(side - 64) as usize] > 0
                );
            }
            assert_eq!(eq.frame()[86], 6);
            eq.master_tick(Instant::now() + Duration::from_millis(310), false);
            assert_eq!(eq.frame()[86], 0);
        }
        assert_eq!(eq.peak.full_scale, [1, 1]);
        assert_eq!(eq.tx, 32);
        println!("PASS isolated master peaks L/R, exact threshold, hold and release");
        let mut flux = mx2_check::bridge::Bridge::default();
        for ch in [0x92, 0x93] {
            for n in [8, 9, 92, 93] {
                for val in [0, 127, 0] {
                    let msg = [ch, n, val];
                    a.send(msg)?;
                    expect(&mut b, msg)?;
                    flux.feedback(msg);
                }
            }
        }
        let mut transfer = |msg| {
            b.send(msg)?;
            expect(&mut a, msg)
        };
        let rev = (1 << 9) | (1 << 39);
        for bits in [0, (1 << 8) | (1 << 38), 0, rev, rev | (1 << 12), 0, rev] {
            flux.input(bits, &mut transfer)?;
        }
        flux.release_flux(&mut transfer)?;
        assert!(flux.flux_profile && flux.eq_profile);
        assert_eq!(flux.flux_tx, [[2, 4]; 2]);
        assert_eq!(flux.flux_rx, [[3, 3]; 2]);
        assert_eq!(flux.flux_down, [[false; 2]; 2]);
        assert_eq!(flux.led, [Some(false); 4]);
        println!("PASS 12 FLX/REV commands, 24 return events, SHIFT change and shutdown");
        let mut loops = mx2_check::bridge::Bridge::default();
        for ch in [0x92, 0x93] {
            for (note, v) in [(100, 0), (101, 127), (32, 0), (32, 127), (69, 127)] {
                let msg = [ch, note, v];
                a.send(msg)?;
                expect(&mut b, msg)?;
                loops.feedback(msg);
            }
        }
        let mut transmit = |msg| {
            b.send(msg)?;
            expect(&mut a, msg)
        };
        let both = (1 << 75) | (1 << 76) | (1 << 78) | (1 << 79);
        let shift = (1 << 12) | (1 << 42);
        loops.controls(0, [15; 6], &mut transmit)?;
        loops.controls(both, [0; 6], &mut transmit)?;
        loops.controls(shift, [0; 6], &mut transmit)?;
        loops.controls(shift | both, [15; 6], &mut transmit)?;
        loops.release_loops(&mut transmit)?;
        assert_eq!(loops.loop_steps, [[1; 4]; 2]);
        assert_eq!(loops.loop_presses, [[1; 4]; 2]);
        assert_eq!(loops.loop_active, [Some(true); 2]);
        assert_eq!(loops.tx, 24);
        assert_eq!(loops.rx, 10);
        for ch in [0x92, 0x93] {
            for n in 64..=76 {
                for v in [127, 0] {
                    let msg = [ch, n, v];
                    a.send(msg)?;
                    expect(&mut b, msg)?;
                    loops.feedback(msg);
                }
            }
        }
        assert_eq!(loops.move_rx, [27; 2]);
        assert_eq!(loops.move_label(0), None);
        assert_eq!(loops.move_label(1), None);
        println!("PASS both decks LOOP/MOVE, 8 rotary messages, 16 press/release, 62 returns");
        let mut fx = mx2_check::bridge::Bridge::default();
        for ch in [0x92, 0x93] {
            for n in [110, 111, 40, 41, 42, 43, 44, 45, 36] {
                let msg = if n == 36 {
                    [ch + 32, 36, 64]
                } else {
                    [ch, n, if n == 44 || n == 45 { 127 } else { 0 }]
                };
                a.send(msg)?;
                expect(&mut b, msg)?;
                fx.feedback(msg);
            }
        }
        let mut tx = |msg| {
            b.send(msg)?;
            expect(&mut a, msg)
        };
        fx.input(0, &mut tx)?;
        for n in 68..=72 {
            fx.input(1 << n, &mut tx)?;
            fx.input(0, &mut tx)?;
        }
        for d in 0..2 {
            let on = 1 << (62 + 4 * d);
            let key = 1 << (68 + d);
            for bits in [on, 0, key, key | on, 0] {
                fx.input(bits, &mut tx)?;
            }
        }
        let mut raw = [2047; 26];
        fx.analog(&raw, &mut tx)?;
        raw[12] = 0;
        raw[17] = 4095;
        fx.analog(&raw, &mut tx)?;
        assert!(fx.fx.custom);
        assert_eq!(fx.tx, 32);
        assert_eq!(fx.rx, 18);
        assert_eq!(fx.fx.selected, [Some(4); 2]);
        assert_eq!(fx.fx.position, [Some(64); 2]);
        assert_eq!(fx.fx.clicks, [[2, 1, 1, 1, 1, 1], [1, 2, 1, 1, 1, 1]]);
        println!(
            "PASS Mixer FX: 5 shared selections, local A/B, both toggles, knobs and 18 returns"
        );
        let mut browse = mx2_check::bridge::Bridge::default();
        for msg in [
            [0x92, 113, 127],
            [0x93, 112, 0],
            [0x92, 90, 127],
            [0x93, 90, 0],
            [0x92, 86, 127],
        ] {
            a.send(msg)?;
            expect(&mut b, msg)?;
            browse.feedback(msg);
        }
        let mut tx = |msg| {
            b.send(msg)?;
            expect(&mut a, msg)
        };
        browse.controls(0, [0; 6], &mut tx)?;
        let mut pushed = Vec::new();
        browse.controls((1 << 74) | (1 << 77), [0; 6], |msg| {
            pushed.push(msg);
            tx(msg)
        })?;
        assert_eq!(
            pushed,
            [
                [0x9a, 89, 127],
                [0x8a, 89, 0],
                [0x9a, 81, 127],
                [0x8a, 81, 0]
            ]
        );
        assert_eq!(browse.tx, 4);
        browse.controls(0, [1, 0, 0, 15, 0, 0], &mut tx)?;
        browse.controls((1 << 12) | (1 << 74), [1, 0, 0, 15, 0, 0], &mut tx)?;
        browse.controls(1 << 36, [1, 0, 0, 0, 0, 0], &mut tx)?;
        browse.controls(0, [1, 0, 0, 0, 0, 0], &mut tx)?;
        assert_eq!(browse.tx, 9);
        assert_eq!(browse.rx, 5);
        let playing_b = [0x93, 90, 127];
        a.send(playing_b)?;
        expect(&mut b, playing_b)?;
        browse.feedback(playing_b);
        let mut right = Vec::new();
        browse.controls(1 << 77, [1, 0, 0, 0, 0, 0], |msg| {
            right.push(msg);
            b.send(msg)?;
            expect(&mut a, msg)
        })?;
        assert_eq!(right, [[0x9a, 89, 127], [0x8a, 89, 0]]);
        println!(
            "PASS Browse: playing A/B focus tracks, stopped B loads, library, search, preview"
        );
        let mut perf = mx2_check::bridge::Bridge::default();
        for msg in [
            [0x92, 115, 0],
            [0x93, 114, 0],
            [0x92, 46, 127],
            [0x93, 46, 127],
            [0xb2, 56, 64],
            [0x92, 47, 127],
        ] {
            a.send(msg)?;
            expect(&mut b, msg)?;
            perf.feedback(msg);
        }
        let mut tx = |msg| {
            b.send(msg)?;
            expect(&mut a, msg)
        };
        perf.controls(0, [0; 6], &mut tx)?;
        let pos = [0, 1, 0, 0, 0, 15];
        perf.controls((1 << 15) | (1 << 45), pos, &mut tx)?;
        perf.controls(0, pos, &mut tx)?;
        assert_eq!(perf.tx, 4);
        perf.controls((1 << 63) | (1 << 73) | (1 << 31), pos, &mut tx)?;
        assert_eq!(perf.tx, 10);
        let mut raw = [0; 26];
        perf.analog(&raw, &mut tx)?;
        raw[18] = 2047;
        raw[0] = 4095;
        perf.analog(&raw, &mut tx)?;
        assert_eq!(perf.tx, 17);
        println!("PASS Key, FX, monitor, MIC and level pickup on isolated ports");
        for (step, (on, gesture)) in [(127, 1u128), (0, 1), (127, 1 | (1 << 12)), (0, 1)]
            .into_iter()
            .enumerate()
        {
            for n in [50, 52] {
                let msg = [0x92, n, on];
                a.send(msg)?;
                expect(&mut b, msg)?;
                perf.feedback(msg);
            }
            let mut out = vec![];
            let mut tx = |msg| {
                out.push(msg);
                b.send(msg)?;
                expect(&mut a, msg)
            };
            perf.controls(0, pos, &mut tx)?;
            perf.controls(gesture, pos, &mut tx)?;
            if step == 3 {
                assert!(out.is_empty());
                assert_eq!(perf.frame()[0], 0);
            } else {
                assert_eq!(
                    out,
                    [
                        [0x9b, 50, 127],
                        [0x8b, 50, 0],
                        [0x9b, 52, 127],
                        [0x8b, 52, 0]
                    ]
                );
            }
        }
        assert_eq!(perf.tx, 29);
        println!("PASS FX KILL, restore and SHIFT clear with slots 1 + 3 on isolated ports");
        for msg in [
            [0x92, 117, 0],
            [0x93, 116, 0],
            [0x92, 14, 127],
            [0x93, 14, 0],
        ] {
            a.send(msg)?;
            expect(&mut b, msg)?;
            perf.feedback(msg);
        }
        let mut notes = Vec::new();
        let mut tx = |msg| {
            notes.push(msg);
            b.send(msg)?;
            expect(&mut a, msg)
        };
        let m = 1 << 14;
        let s = 1 << 13;
        for bits in [0, m, 0, s, m | s, 0, m << 30, (m | s) << 30, 0] {
            perf.controls(bits, pos, &mut tx)?;
        }
        assert_eq!(
            notes,
            [
                [0x90, 14, 127],
                [0x80, 14, 0],
                [0x90, 15, 127],
                [0x80, 15, 0],
                [0x91, 15, 127],
                [0x81, 15, 0]
            ]
        );
        println!("PASS MST and SYNC chord both directions on isolated ports");
        for d in 0..2 {
            for msg in [[0x92 + d, 119, 0], [0x92 + d, 7, 66], [0x92 + d, 61, 83]] {
                a.send(msg)?;
                expect(&mut b, msg)?;
                perf.feedback(msg);
            }
            let shift = 1u128 << (12 + 30 * d);
            let hot = shift << 4;
            let pad = shift << 15;
            let mut notes = Vec::new();
            for bits in [
                0,
                shift,
                shift | hot,
                0,
                pad,
                0,
                shift,
                shift | pad,
                0,
                hot,
                0,
            ] {
                perf.controls(bits, pos, |m| {
                    notes.push(m);
                    b.send(m)?;
                    expect(&mut a, m)
                })?;
            }
            assert_eq!(
                notes[6..10],
                [
                    [0x96 + d, 31, 127],
                    [0x86 + d, 31, 0],
                    [0x96 + d, 39, 127],
                    [0x86 + d, 39, 0]
                ]
            );
            assert_eq!(perf.pads[d as usize][7], Some(66));
        }
        println!("PASS Hot Cue 16, clear and independent colors on isolated A/B decks");
        for d in 0..2u8 {
            let marker = [0x92 + d, 121, 127];
            a.send(marker)?;
            expect(&mut b, marker)?;
            perf.feedback(marker);
            let pattern = 1u128 << (18 + 30 * d);
            for bits in [pattern, 0] {
                perf.controls(bits, pos, |m| {
                    b.send(m)?;
                    expect(&mut a, m)
                })?;
            }
            for i in 0..8 {
                let mut notes = Vec::new();
                for bits in [pattern << (2 + i), 0] {
                    perf.controls(bits, pos, |m| {
                        notes.push(m);
                        b.send(m)?;
                        expect(&mut a, m)
                    })?;
                }
                assert_eq!(notes, [[0x96 + d, 40 + i, 127], [0x86 + d, 40 + i, 0]]);
                for v in [127, 0] {
                    let reply = [0x96 + d, 40 + i, v];
                    a.send(reply)?;
                    expect(&mut b, reply)?;
                    perf.feedback(reply);
                    assert_eq!(perf.sample_on[d as usize][i as usize], v != 0);
                }
            }
        }
        assert_eq!(perf.sample_hits, [8, 8]);
        println!("PASS PATTERN 8 + 8, note pairs and playing feedback on isolated ports");
        for d in 0..2u8 {
            let marker = [0x92 + d, 123, 127];
            a.send(marker)?;
            expect(&mut b, marker)?;
            perf.feedback(marker);
            let roll = 1u128 << (19 + 30 * d);
            for bits in [roll, 0] {
                perf.controls(bits, pos, |m| {
                    b.send(m)?;
                    expect(&mut a, m)
                })?;
            }
            for i in 0..8 {
                let mut notes = Vec::new();
                for bits in [roll << (1 + i), roll << (1 + i), 0] {
                    perf.controls(bits, pos, |m| {
                        notes.push(m);
                        b.send(m)?;
                        expect(&mut a, m)
                    })?;
                }
                assert_eq!(notes, [[0x96 + d, 48 + i, 127], [0x86 + d, 48 + i, 0]]);
                for v in [127, 0] {
                    let reply = [0x96 + d, 48 + i, v];
                    a.send(reply)?;
                    expect(&mut b, reply)?;
                    perf.feedback(reply);
                    assert_eq!(perf.roll_on[d as usize][i as usize], v != 0);
                    assert_eq!(
                        perf.frame()[20 + 30 * d as usize + i as usize],
                        if v == 0 { 12 } else { 15 }
                    );
                }
            }
        }
        assert_eq!(perf.roll_hits, [8, 8]);
        println!("PASS FLUX LOOP 16 holds, releases, orange LED feedback on isolated ports");
    }
    assert!(!b.overflow());
    drop(b);
    thread::sleep(Duration::from_millis(350));
    println!("after {:?}", ports()?);
    Ok(())
}
