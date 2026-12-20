//! Windows MIDI Services transient pair, with only the djay side visible to WinMM.
//! Public interface definitions in microsoft/MIDI, src/in-box/idl/WindowsMidiServices.idl.
#[path = "ump.rs"]
mod ump;
use crate::midi::ports;
use std::{
    ffi::c_void,
    io::{self, Error},
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};
pub use ump::Ump;
pub const DJAY: &str = "MX2 Bridge";
pub const BRIDGE: &str = "MX2 Engine";
#[test]
fn mapping_follows_public_midi_name() {
    let profile = include_str!("../MX2 Bridge.djayMidiMapping");
    let endpoint = format!("<key>endpointName</key><string>{DJAY}</string>");
    assert_eq!(profile.matches(&endpoint).count(), 1);
    assert_ne!(DJAY, BRIDGE);
}
#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct Guid(u32, u16, u16, [u8; 8]);
const SERVICE: Guid = Guid(
    0x2ba15e4e,
    0x5417,
    0x4a66,
    [0x85, 0xb8, 0x2b, 0x22, 0x60, 0xef, 0xbc, 0x84],
);
const TRANSPORT: Guid = Guid(
    0xea264200,
    0x3328,
    0x49e5,
    [0x88, 0x15, 0x73, 0x64, 0x9a, 0x87, 0x48, 0xbe],
);
const CONFIG: Guid = Guid(
    0xf19dd642,
    0x1809,
    0x4497,
    [0x9e, 0xee, 0xf2, 0x30, 0xb1, 0x1b, 0xd6, 0xfb],
);
const LOOPBACK: Guid = Guid(
    0x942bf02d,
    0x93c0,
    0x4ea8,
    [0xb0, 0x3e, 0xd5, 0x11, 0x56, 0xca, 0x75, 0xe1],
);
type Ptr = *mut c_void;
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(p: Ptr, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateGuid(g: *mut Guid) -> i32;
    fn StringFromGUID2(g: *const Guid, out: *mut u16, n: i32) -> i32;
    fn CoCreateInstance(
        g: *const Guid,
        outer: Ptr,
        flags: u32,
        iid: *const Guid,
        p: *mut Ptr,
    ) -> i32;
    fn CoTaskMemFree(p: Ptr);
}
impl Guid {
    fn text(&self) -> String {
        let mut b = [0u16; 39];
        let len = unsafe { StringFromGUID2(self, b.as_mut_ptr(), 39) };
        assert_eq!(len, 39);
        String::from_utf16_lossy(&b[..38])
    }
}
fn ok(hr: i32, op: &str) -> io::Result<()> {
    if hr < 0 {
        Err(Error::other(format!("{op}: 0x{:08X}", hr as u32)))
    } else {
        Ok(())
    }
}
#[repr(C)]
struct Unknown {
    query: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(Ptr) -> u32,
}
#[repr(C)]
struct TransportVt {
    base: Unknown,
    activate: unsafe extern "system" fn(Ptr, *const Guid, *mut Ptr) -> i32,
}
#[repr(C)]
struct ConfigVt {
    base: Unknown,
    init: unsafe extern "system" fn(Ptr, Guid, Ptr, Ptr) -> i32,
    update: unsafe extern "system" fn(Ptr, *const u16, *mut *mut u16) -> i32,
    shutdown: unsafe extern "system" fn(Ptr) -> i32,
}
struct ComObject(Ptr);
impl ComObject {
    unsafe fn table<T>(&self) -> &T {
        &**(self.0 as *const *const T)
    }
}
impl Drop for ComObject {
    fn drop(&mut self) {
        unsafe {
            (self.table::<Unknown>().release)(self.0);
        }
    }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
struct Service {
    config: ComObject,
    _tr: ComObject,
    _apt: Apartment,
}
impl Service {
    fn open() -> io::Result<Self> {
        unsafe {
            ok(CoInitializeEx(null_mut(), 0), "CoInitializeEx")?;
            let apt = Apartment;
            let mut t = null_mut();
            ok(
                CoCreateInstance(&SERVICE, null_mut(), 1, &TRANSPORT, &mut t),
                "MidiSrv",
            )?;
            if t.is_null() {
                return Err(Error::other("MidiSrv unavailable"));
            }
            let tr = ComObject(t);
            let mut p = null_mut();
            ok(
                (tr.table::<TransportVt>().activate)(t, &CONFIG, &mut p),
                "MIDI Activate",
            )?;
            if p.is_null() {
                return Err(Error::other("MIDI config unavailable"));
            }
            let config = ComObject(p);
            ok(
                (config.table::<ConfigVt>().init)(p, LOOPBACK, null_mut(), null_mut()),
                "MIDI Initialize",
            )?;
            Ok(Self {
                config,
                _tr: tr,
                _apt: apt,
            })
        }
    }
    fn request(&self, action: &str) -> io::Result<String> {
        let json = r#"{"endpointTransportPluginSettings":{"@T@":@ACTION@}}"#
            .replace("@T@", &LOOPBACK.text())
            .replace("@ACTION@", action);
        let z: Vec<u16> = json.encode_utf16().chain([0]).collect();
        let mut reply: *mut u16 = null_mut();
        let mut text = String::new();
        let hr = unsafe {
            let hr =
                (self.config.table::<ConfigVt>().update)(self.config.0, z.as_ptr(), &mut reply);
            if !reply.is_null() {
                let mut n = 0;
                while n < 65536 && *reply.add(n) != 0 {
                    n += 1;
                }
                text = String::from_utf16_lossy(std::slice::from_raw_parts(reply, n));
                CoTaskMemFree(reply.cast());
            }
            hr
        };
        let flat = text.split_ascii_whitespace().collect::<String>();
        if hr < 0 || !flat.contains("\"success\":true") {
            return Err(Error::other(format!(
                "MIDI Services 0x{:08X} {}",
                hr as u32, text
            )));
        }
        Ok(text)
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        unsafe {
            (self.config.table::<ConfigVt>().shutdown)(self.config.0);
        }
    }
}
fn engine_path(reply: &str, tag: &str) -> io::Result<String> {
    let bad = || Error::other("Windows MIDI Services: нет адреса UMP");
    let value = reply
        .split_once(r#""endpointB""#)
        .ok_or_else(bad)?
        .1
        .trim_start()
        .strip_prefix(':')
        .ok_or_else(bad)?
        .trim_start()
        .strip_prefix('"')
        .ok_or_else(bad)?;
    let path = value
        .split_once('"')
        .ok_or_else(bad)?
        .0
        .replace(r"\\", r"\");
    if !path
        .to_ascii_lowercase()
        .contains(&format!("#midiu_loop_b_{}b#", tag.to_ascii_lowercase()))
        || path.contains('\0')
    {
        return Err(bad());
    }
    Ok(path)
}
struct Pair {
    private_id: String,
    service: Service,
    assoc: String,
    live: bool,
}
impl Pair {
    fn create(test: bool) -> io::Result<Self> {
        let (a, b, tag) = if test {
            ("MX2 Verify A", "MX2 Verify B", "MX2VERIFY")
        } else {
            (DJAY, BRIDGE, "MX2BRIDGE")
        };
        let (ins, outs) = ports()?;
        if ins
            .iter()
            .chain(outs.iter())
            .any(|n| n.eq_ignore_ascii_case(a) || n.eq_ignore_ascii_case(b))
        {
            return Err(Error::other(
                "Порт MX2 уже занят. Проверь вторую копию моста.",
            ));
        }
        let service = Service::open()?;
        let mut g = Guid::default();
        ok(unsafe { CoCreateGuid(&mut g) }, "Association")?;
        let assoc = g.text();
        let cmd=r#"{"create":{"@ID@":{"endpointA":{"name":"@A@","description":"MX2 control surface","uniqueIdentifier":"@TAG@A","umpOnly":false},"endpointB":{"name":"@B@","description":"MX2 local engine","uniqueIdentifier":"@TAG@B","umpOnly":true}}}}"#.replace("@ID@",&assoc).replace("@A@",a).replace("@B@",b).replace("@TAG@",tag);
        let reply = service.request(&cmd)?;
        let mut pair = Self {
            private_id: String::new(),
            service,
            assoc,
            live: true,
        };
        pair.private_id = engine_path(&reply, tag)?;
        Ok(pair)
    }
    fn wait_public(&self, test: bool) -> io::Result<()> {
        let (a, b) = if test {
            ("MX2 Verify A", "MX2 Verify B")
        } else {
            (DJAY, BRIDGE)
        };
        let start = Instant::now();
        loop {
            let (ins, outs) = ports()?;
            if ins
                .iter()
                .chain(outs.iter())
                .any(|s| s.eq_ignore_ascii_case(b))
            {
                return Err(Error::other("Windows exposed the UMP-only port"));
            }
            if ins.iter().any(|s| s == a) && outs.iter().any(|s| s == a) {
                return Ok(());
            }
            if start.elapsed() > Duration::from_secs(12) {
                return Err(Error::other(format!(
                    "Нет портов WinMM. IN={ins:?}, OUT={outs:?}"
                )));
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    fn close(&mut self) -> io::Result<()> {
        if self.live {
            self.service
                .request(&format!(r#"{{"remove":["{}"]}}"#, self.assoc))?;
            self.live = false;
        }
        Ok(())
    }
}
impl Drop for Pair {
    fn drop(&mut self) {
        let _ = self.close();
    }
}
