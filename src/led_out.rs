//! Optional MX2 LED output. Only a complete 0x80 report can be sent.

use super::*;

const LED_BYTES: usize = 105;
const REPORT_LEN: usize = 1 + LED_BYTES;
const WRITE_TIMEOUT_MS: u32 = 200;

#[link(name = "kernel32")]
extern "system" {
    fn WriteFile(
        file: RawHandle,
        buffer: *const c_void,
        len: u32,
        written: *mut u32,
        op: *mut Overlapped,
    ) -> i32;
}

pub struct LedWriter {
    file: File,
    event: OwnedHandle,
}

pub struct LedTarget(OsString);

impl Device {
    // Transfer only the collection name to the output thread, never the reader.
    pub fn led_target(&self) -> LedTarget {
        LedTarget(self.path.clone())
    }

    pub fn led_writer(&self) -> io::Result<LedWriter> {
        self.led_target().open()
    }
}

impl LedTarget {
    /// Reopen only this reader's exact HID collection. Never select another MX2.
    pub fn open(&self) -> io::Result<LedWriter> {
        let file = OpenOptions::new()
            .write(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OVERLAPPED)
            .open(&self.0)?;
        if !check_collection(&file)? {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "The output handle does not identify the MX2 control collection",
            ));
        }
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(Error::last_os_error());
        }
        let event = unsafe { OwnedHandle::from_raw_handle(event) };
        Ok(LedWriter { file, event })
    }
}

fn led_report(data: &[u8; LED_BYTES]) -> io::Result<[u8; REPORT_LEN]> {
    if data.iter().any(|&v| v > 0x7f) {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "MX2 LED values must be in 0..=127",
        ));
    }
    let mut report = [0; REPORT_LEN];
    report[0] = 0x80;
    report[1..].copy_from_slice(data);
    Ok(report)
}

impl LedWriter {
    /// Submit one frame. Request cancellation after 200 ms, then wait for the
    /// driver to release both stack buffers before returning.
    pub fn send(&mut self, data: &[u8; LED_BYTES]) -> io::Result<()> {
        let report = led_report(data)?;
        let file = self.file.as_raw_handle();
        let event = self.event.as_raw_handle();
        let mut overlapped = Overlapped {
            internal: 0,
            internal_high: 0,
            offset: [0; 2],
            event,
        };
        let op = std::ptr::addr_of_mut!(overlapped);
        let ok = unsafe {
            WriteFile(
                file,
                report.as_ptr().cast(),
                REPORT_LEN as u32,
                null_mut(),
                op,
            )
        };
        let count = unsafe { finish_io(file, event, op, ok, WRITE_TIMEOUT_MS) }?
            .ok_or_else(|| Error::new(ErrorKind::TimedOut, "MX2 LED write timed out"))?;
        // Never retry a suffix. Every WriteFile must start with the report ID.
        if count != REPORT_LEN as u32 {
            return Err(Error::new(
                ErrorKind::WriteZero,
                "Incomplete MX2 LED report",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn led_output_is_one_fixed_report_with_seven_bit_data() {
        let mut values = [0x7f; 105];
        values[0] = 0;
        let frame = led_report(&values).unwrap();
        assert_eq!(frame.len(), 106);
        assert_eq!(frame[0], 0x80);
        assert_eq!(frame[1..], values);
        values[104] = 0x80;
        assert_eq!(
            led_report(&values).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }
}
