//! Windows MIDI Services. The public end remains a MIDI 1.0 WinMM port.
//! The private engine opens the UMP interface returned by our create request.
//! ABI: microsoft/MIDI src/in-box/idl/WindowsMidiServices.idl.
use super::*;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    mpsc::{self, Receiver, SyncSender},
    Arc,
};

const BIDI: Guid = Guid(
    0xb89bbb45,
    0x7001,
    0x4bea,
    [0xbb, 0xd8, 0xc7, 0xcc, 0x26, 0xe7, 0x83, 0x6c],
);
const TRACK: Guid = Guid(
    0x194c2746,
    0x3ae5,
    0x419a,
    [0x94, 0xd9, 0x20, 0x41, 0x6c, 0x7d, 0xbe, 0xfe],
);
const CALLBACK: Guid = Guid(
    0x4d6a29e5,
    0xdf4f,
    0x4a2d,
    [0xa9, 0x23, 0x9b, 0x23, 0xb3, 0xf2, 0xd6, 0xf6],
);
const IUNK: Guid = Guid(0, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
#[repr(C)]
struct Params {
    flags: u32,
    format: u32,
    component: Guid,
}
#[repr(C)]
struct BidiVt {
    base: Unknown,
    init: unsafe extern "system" fn(Ptr, *const u16, *mut Params, *mut u32, Ptr, i64, Guid) -> i32,
    shutdown: unsafe extern "system" fn(Ptr) -> i32,
    send: unsafe extern "system" fn(Ptr, u32, *const u32, u32, i64) -> i32,
}
#[repr(C)]
struct SessionVt {
    base: Unknown,
    init: unsafe extern "system" fn(Ptr) -> i32,
    add: unsafe extern "system" fn(Ptr, Guid, *const u16) -> i32,
    update: usize,
    remove: unsafe extern "system" fn(Ptr, Guid) -> i32,
    list: usize,
    shutdown: unsafe extern "system" fn(Ptr) -> i32,
}
#[repr(C)]
struct CallbackVt {
    query: unsafe extern "system" fn(Ptr, *const Guid, *mut Ptr) -> i32,
    add: unsafe extern "system" fn(Ptr) -> u32,
    release: unsafe extern "system" fn(Ptr) -> u32,
    recv: unsafe extern "system" fn(Ptr, u32, *const u32, u32, i64, i64) -> i32,
}

type Message = [u8; 3];
fn pack([status, a, b]: Message) -> io::Result<u32> {
    if !(0x80..=0xef).contains(&status) || a > 127 || b > 127 {
        return Err(Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid MIDI channel message",
        ));
    }
    Ok(u32::from_be_bytes([0x20, status, a, b]))
}
fn decode(words: impl Iterator<Item = u32>, mut emit: impl FnMut(Message)) {
    // Length in words by UMP message type. Skip the entire unsupported message,
    // even if its second word could look like a note in group 0.
    const LENGTHS: [u8; 16] = [1, 1, 1, 2, 2, 4, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4];
    let mut skip = 0;
    for word in words {
        if skip != 0 {
            skip -= 1;
            continue;
        }
        skip = LENGTHS[(word >> 28) as usize] - 1;
        let [h, s, a, b] = word.to_be_bytes();
        if h == 0x20 && (0x80..=0xef).contains(&s) && a < 128 && b < 128 {
            emit([s, a, b]);
        }
    }
}
// An Arc owns the callback for the connection. Each COM reference holds
// another strong reference, so a late callback can never reach a new session.
#[repr(C)]
struct Callback {
    vt: &'static CallbackVt,
    refs: AtomicU32,
    tx: SyncSender<Message>,
    overflow: AtomicBool,
}
unsafe extern "system" fn query(p: Ptr, i: *const Guid, o: *mut Ptr) -> i32 {
    if i.is_null() || o.is_null() {
        return 0x80004003u32 as i32;
    }
    *o = null_mut();
    if *i == IUNK || *i == CALLBACK {
        *o = p;
        add(p);
        0
    } else {
        0x80004002u32 as i32
    }
}
unsafe extern "system" fn add(p: Ptr) -> u32 {
    let c = p.cast::<Callback>();
    Arc::increment_strong_count(c);
    (*c).refs.fetch_add(1, Ordering::Relaxed) + 1
}
unsafe extern "system" fn release(p: Ptr) -> u32 {
    let c = p.cast::<Callback>();
    let n = (*c).refs.fetch_sub(1, Ordering::Relaxed) - 1;
    Arc::decrement_strong_count(c);
    n
}
unsafe extern "system" fn recv(p: Ptr, _: u32, m: *const u32, n: u32, _: i64, _: i64) -> i32 {
    if m.is_null() || n % 4 != 0 {
        return 0x80070057u32 as i32;
    }
    let c = &*p.cast::<Callback>();
    decode(
        (0..n as usize / 4).map(|i| m.add(i).read_unaligned()),
        |msg| {
            if c.tx.try_send(msg).is_err() {
                c.overflow.store(true, Ordering::Release);
            }
        },
    );
    0
}
static VT: CallbackVt = CallbackVt {
    query,
    add,
    release,
    recv,
};
impl Pair {
    unsafe fn activate(&self, id: &Guid) -> io::Result<ComObject> {
        let tr = &self.service._tr;
        let mut o = null_mut();
        ok(
            (tr.table::<TransportVt>().activate)(tr.0, id, &mut o),
            "MIDI Activate",
        )?;
        if o.is_null() {
            return Err(Error::other("MIDI interface unavailable"));
        }
        Ok(ComObject(o))
    }
}
// Field order releases the endpoint and session before removing the pair
// and uninitializing the apartment, including on partial startup failures.
pub struct Ump {
    endpoint: ComObject,
    tracker: ComObject,
    id: Guid,
    initialized: bool,
    registered: bool,
    opened: bool,
    failed: bool,
    callback: Arc<Callback>,
    rx: Receiver<Message>,
    _pair: Pair,
}
impl Ump {
    pub fn open(test: bool) -> io::Result<Self> {
        let pair = Pair::create(test)?;
        let address: Vec<_> = pair.private_id.encode_utf16().chain([0]).collect();
        let name: Vec<_> = if test { "MX2 Verify" } else { "MX2 Bridge" }
            .encode_utf16()
            .chain([0])
            .collect();
        let (tx, rx) = mpsc::sync_channel(8192);
        let callback = Arc::new(Callback {
            vt: &VT,
            refs: AtomicU32::new(1),
            tx,
            overflow: AtomicBool::new(false),
        });
        unsafe {
            let mut id = Guid::default();
            ok(CoCreateGuid(&mut id), "MIDI session ID")?;
            let mut s = Self {
                endpoint: pair.activate(&BIDI)?,
                tracker: pair.activate(&TRACK)?,
                id,
                initialized: false,
                registered: false,
                opened: false,
                failed: false,
                callback,
                rx,
                _pair: pair,
            };
            let tv = s.tracker.table::<SessionVt>();
            ok((tv.init)(s.tracker.0), "MIDI session init")?;
            s.initialized = true;
            ok((tv.add)(s.tracker.0, id, name.as_ptr()), "MIDI session add")?;
            s.registered = true;
            let mut params = Params {
                flags: 0,
                format: 2,
                component: Guid::default(),
            };
            let mut mm = 0;
            let bv = s.endpoint.table::<BidiVt>();
            ok(
                (bv.init)(
                    s.endpoint.0,
                    address.as_ptr(),
                    &mut params,
                    &mut mm,
                    Arc::as_ptr(&s.callback) as Ptr,
                    0,
                    id,
                ),
                "UMP open",
            )?;
            s.opened = true;
            if params.format != 2 {
                return Err(Error::other("UMP unavailable"));
            }
            s._pair.wait_public(test)?;
            Ok(s)
        }
    }
    pub fn send(&mut self, msg: Message) -> io::Result<()> {
        let word = pack(msg)?;
        let result = unsafe {
            ok(
                (self.endpoint.table::<BidiVt>().send)(self.endpoint.0, 0, &word, 4, 0),
                "UMP send",
            )
        };
        self.failed |= result.is_err();
        result
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    pub fn poll(&mut self) -> Option<Message> {
        self.rx.try_recv().ok()
    }
    pub fn overflow(&self) -> bool {
        self.callback.overflow.load(Ordering::Acquire)
    }
}
impl Drop for Ump {
    fn drop(&mut self) {
        unsafe {
            if self.opened {
                (self.endpoint.table::<BidiVt>().shutdown)(self.endpoint.0);
            }
            let tv = self.tracker.table::<SessionVt>();
            if self.registered {
                (tv.remove)(self.tracker.0, self.id);
            }
            if self.initialized {
                (tv.shutdown)(self.tracker.0);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ump_channel_voice() {
        let mut out = vec![];
        let m = [
            [0x90, 29, 127],
            [0x80, 29, 0],
            [0xbf, 40, 43],
            [0xe1, 127, 123],
        ];
        decode(m.map(|x| pack(x).unwrap()).into_iter(), |x| out.push(x));
        assert_eq!(out, m);
        assert_eq!(pack(m[0]).unwrap(), 0x20901d7f);
        assert!(pack([0xf0, 0, 0]).is_err());
        assert!(pack([0x90, 128, 0]).is_err());
    }
    #[test]
    fn packets_obey_word_count_and_group() {
        let mut out = vec![];
        decode(
            [
                0x40900000, 0x20900370, 0x21900070, 0x20900080, 0x20b0407f, 0xf0000000, 0x20900070,
            ]
            .into_iter(),
            |x| out.push(x),
        );
        assert_eq!(out, [[0xb0, 64, 127]]);
    }
}
