//! Windows Traktor MX2 input. Test lights use a separate, optional output handle.

use std::ffi::{c_void, OsString};
use std::fs::{File, OpenOptions};
use std::io::{self, Error, ErrorKind};
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::ptr::{null, null_mut};

const INPUT_LEN: usize = 53;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const CR_BUFFER_SMALL: u32 = 0x1a;
const HIDP_STATUS_SUCCESS: i32 = 0x0011_0000;
const ERROR_IO_PENDING: i32 = 997;
const ERROR_OPERATION_ABORTED: i32 = 995;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 258;

#[repr(C)]
#[derive(Default)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
#[derive(Default)]
struct HidAttributes {
    size: u32,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
#[derive(Default)]
struct HidCaps {
    usage: u16,
    page: u16,
    input_len: u16,
    output_len: u16,
    feature_len: u16,
    reserved: [u16; 17],
    counts: [u16; 10],
}

#[repr(C)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: [u32; 2],
    event: RawHandle,
}

#[link(name = "cfgmgr32")]
extern "system" {
    fn CM_Get_Device_Interface_List_SizeW(
        count: *mut u32,
        class: *const Guid,
        id: *const u16,
        flags: u32,
    ) -> u32;
    fn CM_Get_Device_Interface_ListW(
        class: *const Guid,
        id: *const u16,
        buffer: *mut u16,
        count: u32,
        flags: u32,
    ) -> u32;
}

#[link(name = "hid")]
extern "system" {
    fn HidD_GetHidGuid(class: *mut Guid);
    fn HidD_GetAttributes(file: RawHandle, attrs: *mut HidAttributes) -> u8;
    fn HidD_GetPreparsedData(file: RawHandle, data: *mut *mut c_void) -> u8;
    fn HidD_FreePreparsedData(data: *mut c_void) -> u8;
    fn HidP_GetCaps(data: *mut c_void, caps: *mut HidCaps) -> i32;
    fn HidD_GetInputReport(file: RawHandle, buffer: *mut c_void, len: u32) -> u8;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(
        attrs: *const c_void,
        manual_reset: i32,
        initial: i32,
        name: *const u16,
    ) -> RawHandle;
    fn ReadFile(
        file: RawHandle,
        buffer: *mut c_void,
        len: u32,
        read: *mut u32,
        op: *mut Overlapped,
    ) -> i32;
    fn WaitForSingleObject(handle: RawHandle, timeout: u32) -> u32;
    fn CancelIoEx(file: RawHandle, op: *mut Overlapped) -> i32;
    fn GetOverlappedResult(file: RawHandle, op: *mut Overlapped, read: *mut u32, wait: i32) -> i32;
}

fn interfaces() -> io::Result<Vec<u16>> {
    let mut class = Guid::default();
    unsafe { HidD_GetHidGuid(&mut class) };
    // CM_GET_DEVICE_INTERFACE_LIST_PRESENT = 0. A hot-plug can grow the list
    // between the size query and the actual MULTI_SZ retrieval.
    loop {
        let mut n = 0;
        let rc = unsafe { CM_Get_Device_Interface_List_SizeW(&mut n, &class, null(), 0) };
        if rc != 0 {
            return Err(Error::other(format!(
                "HID interface list size: CONFIGRET {rc:#x}"
            )));
        }
        let mut paths = vec![0u16; n as usize];
        let rc = unsafe { CM_Get_Device_Interface_ListW(&class, null(), paths.as_mut_ptr(), n, 0) };
        match rc {
            0 => return Ok(paths),
            CR_BUFFER_SMALL => continue,
            _ => {
                return Err(Error::other(format!(
                    "HID interface list: CONFIGRET {rc:#x}"
                )))
            }
        }
    }
}

fn open_collection(path: &[u16]) -> io::Result<Option<File>> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OVERLAPPED)
        .open(OsString::from_wide(path))?;
    Ok(check_collection(&file)?.then_some(file))
}

fn check_collection(file: &File) -> io::Result<bool> {
    let handle = file.as_raw_handle();
    let mut attrs = HidAttributes {
        size: size_of::<HidAttributes>() as u32,
        ..Default::default()
    };
    if unsafe { HidD_GetAttributes(handle, &mut attrs) } == 0 {
        return Err(Error::last_os_error());
    }
    if (attrs.vendor, attrs.product) != (0x17cc, 0x2420) {
        return Ok(false);
    }
    let mut data = null_mut();
    let mut caps = HidCaps::default();
    if unsafe { HidD_GetPreparsedData(handle, &mut data) } == 0 {
        return Err(Error::last_os_error());
    }
    let status = unsafe { HidP_GetCaps(data, &mut caps) };
    unsafe { HidD_FreePreparsedData(data) };
    if status != HIDP_STATUS_SUCCESS {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!("HidP_GetCaps: {status:#x}"),
        ));
    }
    if (caps.page, caps.usage) != (0xff01, 0) {
        return Ok(false);
    }
    if (caps.input_len, caps.output_len) != (INPUT_LEN as u16, 106) {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!(
                "MX2 HID report lengths: {}/{} (expected 53/106)",
                caps.input_len, caps.output_len
            ),
        ));
    }
    Ok(true)
}

#[path = "led_out.rs"]
pub mod led_out;

pub struct Device {
    path: OsString,
    file: File,
    event: OwnedHandle,
}

impl Device {
    pub fn open() -> io::Result<Self> {
        let paths = interfaces()?;
        let mut failure = None;
        for path in paths.split(|&c| c == 0).take_while(|p| !p.is_empty()) {
            // Avoid opening unrelated HID devices, even for identification.
            if !String::from_utf16_lossy(path)
                .to_ascii_lowercase()
                .contains("vid_17cc&pid_2420")
            {
                continue;
            }
            match open_collection(path) {
                Ok(Some(file)) => {
                    let event = unsafe { CreateEventW(null(), 1, 0, null()) };
                    if event.is_null() {
                        return Err(Error::last_os_error());
                    }
                    // Unique manual-reset event. File and OwnedHandle both close on drop.
                    let event = unsafe { OwnedHandle::from_raw_handle(event) };
                    return Ok(Self {
                        file,
                        event,
                        path: OsString::from_wide(path),
                    });
                }
                Ok(None) => continue,
                Err(e) => failure = Some(e),
            }
        }
        Err(failure.unwrap_or_else(|| {
            Error::new(
                ErrorKind::NotFound,
                "Traktor MX2 HID 17CC:2420 FF01:0000 not found",
            )
        }))
    }

    /// Fetch current state once at startup. Use read() for the event stream.
    pub fn seed(&self, id: u8) -> io::Result<[u8; INPUT_LEN]> {
        let mut report = [0; INPUT_LEN];
        report[0] = id;
        let ok = unsafe {
            HidD_GetInputReport(
                self.file.as_raw_handle(),
                report.as_mut_ptr().cast(),
                INPUT_LEN as u32,
            )
        };
        if ok == 0 {
            return Err(Error::last_os_error());
        }
        if report[0] != id {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "Unexpected MX2 seed report ID",
            ));
        }
        Ok(report)
    }

    /// Return None on a cancelled timeout. A completed report wins a cancellation race.
    pub fn read(&mut self, timeout_ms: u32) -> io::Result<Option<[u8; INPUT_LEN]>> {
        let file = self.file.as_raw_handle();
        let event = self.event.as_raw_handle();
        let mut report = [0u8; INPUT_LEN];
        let mut overlapped = Overlapped {
            internal: 0,
            internal_high: 0,
            offset: [0; 2],
            event,
        };
        let op = std::ptr::addr_of_mut!(overlapped);
        // Only one pending read per Device. Windows resets the event when
        // starting pending I/O. Keep both stack buffers alive until completion.
        let ok = unsafe {
            ReadFile(
                file,
                report.as_mut_ptr().cast(),
                INPUT_LEN as u32,
                null_mut(),
                op,
            )
        };
        let Some(count) = (unsafe { finish_io(file, event, op, ok, timeout_ms) })? else {
            return Ok(None);
        };
        // HIDClass normally pads all reports to 53 bytes. Also accept complete
        // short reports, leaving their unused bytes zeroed.
        let minimum = match report[0] {
            1 => 15,
            3 => 20,
            _ => INPUT_LEN as u32,
        };
        if count < minimum {
            return Err(Error::new(
                ErrorKind::UnexpectedEof,
                "Truncated MX2 HID report",
            ));
        }
        Ok(Some(report))
    }
}

// Both buffers and the OVERLAPPED must outlive completion, even on cancellation.
// Call immediately after starting the operation to preserve GetLastError.
unsafe fn finish_io(
    file: RawHandle,
    event: RawHandle,
    op: *mut Overlapped,
    ok: i32,
    timeout_ms: u32,
) -> io::Result<Option<u32>> {
    let mut count = 0u32;
    let mut timed_out = false;
    let mut wait_error = None;
    if ok == 0 {
        let err = Error::last_os_error();
        if err.raw_os_error() != Some(ERROR_IO_PENDING) {
            return Err(err);
        }
        let wait = unsafe { WaitForSingleObject(event, timeout_ms) };
        if wait != WAIT_OBJECT_0 {
            timed_out = wait == WAIT_TIMEOUT;
            if !timed_out {
                wait_error = Some(Error::last_os_error());
            }
            // CancelIoEx only requests cancellation. Always reap this exact
            // operation, including when it finished just before cancellation.
            unsafe { CancelIoEx(file, op) };
        }
    }
    let done = unsafe { GetOverlappedResult(file, op, &mut count, 1) };
    if let Some(err) = wait_error {
        return Err(err);
    }
    if done == 0 {
        let err = Error::last_os_error();
        if timed_out && err.raw_os_error() == Some(ERROR_OPERATION_ABORTED) {
            return Ok(None);
        }
        return Err(err);
    }
    Ok(Some(count))
}
