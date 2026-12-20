//! WinMM short messages on one explicitly named input/output pair.

use std::collections::BTreeMap;
use std::io::{self, Error, ErrorKind};
use std::mem::size_of;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, MutexGuard};

const CALLBACK_FUNCTION: u32 = 0x0003_0000;
const MIM_DATA: u32 = 0x3c3;
const MIM_MOREDATA: u32 = 0x3cc;

#[repr(C)]
#[derive(Default)]
struct InCaps {
    manufacturer: u16,
    product: u16,
    version: u32,
    name: [u16; 32],
    support: u32,
}

#[repr(C)]
#[derive(Default)]
struct OutCaps {
    manufacturer: u16,
    product: u16,
    version: u32,
    name: [u16; 32],
    technology: u16,
    voices: u16,
    notes: u16,
    channels: u16,
    support: u32,
}

// HMIDIIN/HMIDIOUT are opaque, pointer-sized Windows handle values.
#[link(name = "winmm")]
extern "system" {
    fn midiInGetNumDevs() -> u32;
    fn midiOutGetNumDevs() -> u32;
    fn midiInGetDevCapsW(id: usize, caps: *mut InCaps, len: u32) -> u32;
    fn midiOutGetDevCapsW(id: usize, caps: *mut OutCaps, len: u32) -> u32;
    fn midiInOpen(handle: *mut usize, id: u32, callback: usize, instance: usize, flags: u32)
        -> u32;
    fn midiOutOpen(
        handle: *mut usize,
        id: u32,
        callback: usize,
        instance: usize,
        flags: u32,
    ) -> u32;
    fn midiInStart(handle: usize) -> u32;
    fn midiInStop(handle: usize) -> u32;
    fn midiInClose(handle: usize) -> u32;
    fn midiOutClose(handle: usize) -> u32;
    fn midiOutShortMsg(handle: usize, message: u32) -> u32;
}

fn check(api: &str, rc: u32) -> io::Result<()> {
    let kind = match rc {
        0 => return Ok(()),
        2 | 6 => ErrorKind::NotFound,
        4 | 12 => ErrorKind::ResourceBusy,
        5 => ErrorKind::NotConnected,
        _ => ErrorKind::Other,
    };
    Err(Error::new(kind, format!("{api}: WinMM error {rc}")))
}

fn decode_name(name: &[u16]) -> io::Result<String> {
    let len = name.iter().position(|&w| w == 0).unwrap_or(name.len());
    String::from_utf16(&name[..len]).map_err(|e| Error::new(ErrorKind::InvalidData, e))
}

fn input_name(id: usize) -> io::Result<String> {
    let mut caps = InCaps::default();
    check("midiInGetDevCapsW", unsafe {
        midiInGetDevCapsW(id, &mut caps, size_of::<InCaps>() as u32)
    })?;
    decode_name(&caps.name)
}

fn output_name(id: usize) -> io::Result<String> {
    let mut caps = OutCaps::default();
    check("midiOutGetDevCapsW", unsafe {
        midiOutGetDevCapsW(id, &mut caps, size_of::<OutCaps>() as u32)
    })?;
    decode_name(&caps.name)
}

/// Return input names first, then output names, retaining WinMM device indices.
pub fn ports() -> io::Result<(Vec<String>, Vec<String>)> {
    let inputs = (0..unsafe { midiInGetNumDevs() } as usize)
        .map(input_name)
        .collect::<io::Result<_>>()?;
    let outputs = (0..unsafe { midiOutGetNumDevs() } as usize)
        .map(output_name)
        .collect::<io::Result<_>>()?;
    Ok((inputs, outputs))
}

fn port_id(names: &[String], name: &str, direction: &str) -> io::Result<u32> {
    let key = name.to_lowercase();
    let mut matches = names
        .iter()
        .enumerate()
        .filter(|(_, s)| s.to_lowercase() == key);
    let (index, _) = matches.next().ok_or_else(|| {
        Error::new(
            ErrorKind::NotFound,
            format!("MIDI {direction} port {name:?} not found"),
        )
    })?;
    if matches.next().is_some() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            format!("More than one MIDI {direction} port named {name:?}"),
        ));
    }
    Ok(index as u32)
}

// WinMM only sees a nonreusable token, never a pointer into Midi. An active
// callback borrows its sender under the lock. A late callback finds no sender.
// Neither registration nor teardown holds this lock across any WinMM calls.
type Routes = BTreeMap<usize, Sender<[u8; 3]>>;
static ROUTES: Mutex<Routes> = Mutex::new(BTreeMap::new());
static NEXT_TOKEN: AtomicUsize = AtomicUsize::new(1);

fn routes() -> MutexGuard<'static, Routes> {
    ROUTES.lock().unwrap_or_else(|e| e.into_inner())
}

extern "system" fn on_input(_: usize, event: u32, token: usize, data: usize, _: usize) {
    if matches!(event, MIM_DATA | MIM_MOREDATA) {
        let [status, a, b, _] = (data as u32).to_le_bytes();
        if let Some(tx) = routes().get(&token) {
            let _ = tx.send([status, a, b]);
        }
    }
}

pub struct Midi {
    input: usize,
    output: usize,
    token: usize,
    rx: Receiver<[u8; 3]>,
}

impl Midi {
    pub fn open(name: &str) -> io::Result<Self> {
        if name.trim().is_empty() {
            return Err(Error::new(ErrorKind::InvalidInput, "Empty MIDI port name"));
        }
        let (inputs, outputs) = ports()?;
        let in_id = port_id(&inputs, name, "IN")?;
        let out_id = port_id(&outputs, name, "OUT")?;
        let token = NEXT_TOKEN
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| Error::other("MIDI callback token space exhausted"))?;
        let (tx, rx) = mpsc::channel();
        let mut midi = Self {
            input: 0,
            output: 0,
            token,
            rx,
        };
        routes().insert(token, tx);
        // Store handles only after successful opens, so Drop covers partial failure.
        let mut input = 0;
        check("midiInOpen", unsafe {
            midiInOpen(
                &mut input,
                in_id,
                on_input as *const () as usize,
                token,
                CALLBACK_FUNCTION,
            )
        })?;
        midi.input = input;
        let mut output = 0;
        check("midiOutOpen", unsafe {
            midiOutOpen(&mut output, out_id, 0, 0, 0)
        })?;
        midi.output = output;
        // Hot-plug can reorder port indices. Recheck both actual handles before use.
        if input_name(input)? != inputs[in_id as usize]
            || output_name(output)? != outputs[out_id as usize]
        {
            return Err(Error::new(
                ErrorKind::NotConnected,
                "MIDI ports changed during open",
            ));
        }
        check("midiInStart", unsafe { midiInStart(input) })?;
        Ok(midi)
    }

    /// Send a channel voice message with explicit status and seven-bit data.
    pub fn send(&mut self, [status, a, b]: [u8; 3]) -> io::Result<()> {
        if !(0x80..=0xef).contains(&status) || a > 127 || b > 127 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "Invalid MIDI channel message",
            ));
        }
        let word = u32::from_le_bytes([status, a, b, 0]);
        check("midiOutShortMsg", unsafe {
            midiOutShortMsg(self.output, word)
        })
    }

    pub fn poll(&mut self) -> Option<[u8; 3]> {
        self.rx.try_recv().ok()
    }
}

impl Drop for Midi {
    fn drop(&mut self) {
        routes().remove(&self.token);
        // No long-message buffers were submitted. Never send an output reset.
        unsafe {
            if self.input != 0 {
                midiInStop(self.input);
                midiInClose(self.input);
            }
            if self.output != 0 {
                midiOutClose(self.output);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_unique_full_name_matches() {
        let names = ["MX2 B".to_string(), "MX2 A".to_string(), "Джей".to_string()];
        assert_eq!(port_id(&names, "mx2 a", "IN").unwrap(), 1);
        assert_eq!(port_id(&names, "ДЖЕЙ", "OUT").unwrap(), 2);
        assert!(port_id(&names, "MX2", "IN").is_err());
        assert!(port_id(&names, " MX2 A", "OUT").is_err());
        assert!(port_id(&["mx2".into(), "MX2".into()], "Mx2", "IN").is_err());
    }

    #[test]
    fn short_input_is_queued_and_late_callbacks_are_ignored() {
        // Zero is reserved and never assigned to real callbacks.
        let (tx, rx) = mpsc::channel();
        routes().insert(0, tx);
        on_input(0, 0x3c1, 0, 0, 0);
        on_input(0, MIM_DATA, 0, 0x7f4291, 0);
        on_input(0, MIM_MOREDATA, 0, 0x004281, 0);
        routes().remove(&0);
        on_input(0, MIM_DATA, 0, 0x7f4291, 0);
        assert_eq!(rx.try_recv().unwrap(), [0x91, 0x42, 0x7f]);
        assert_eq!(rx.try_recv().unwrap(), [0x81, 0x42, 0]);
        assert!(rx.try_recv().is_err());
        assert_eq!((size_of::<InCaps>(), size_of::<OutCaps>()), (76, 84));
    }
}
