// The cable (docs/desk-device-spec.md 7.2): the serial ports of the devices
// that wear Espressif's vendor id, and the lines said over them. Every line is
// `CQ1 ` + compact JSON + newline, 1024 bytes at most; the firmware prints its
// boot log on the same port, so any other line is ignored.
//
// Which ports: registry only, so no other port is ever opened (a modem or an
// instrument gets no stray bytes). Enum\USB\VID_303A* names every port such a
// device has had; HARDWARE\DEVICEMAP\SERIALCOMM names the ports that are here
// now; the list is what is in both.
//
// The lister and the opener are a trait ([Ports]), so the ops are tested
// against a fake serial end (fake.rs).

use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use serde_json::Value;
use zeroize::Zeroizing;

const PREFIX: &str = "CQ1 ";
/// A line at most, its prefix and its newline counted.
pub const LINE_MAX: usize = 1024;
#[cfg(windows)]
const VENDOR: &str = "VID_303A";

/// An open port. A read returns 0 when nothing came in its own short time, so
/// no caller blocks for ever.
pub trait Line: Read + Write {}
impl<T: Read + Write> Line for T {}

pub trait Ports {
    /// the COM names of the devices' ports that are here now
    fn list(&self) -> Vec<String>;
    fn open(&self, name: &str) -> io::Result<Box<dyn Line>>;
}

/// The machine's ports.
pub struct Usb;

#[cfg(windows)]
impl Ports for Usb {
    fn list(&self) -> Vec<String> {
        here(reg::espressif_ports(VENDOR), &reg::present_ports())
    }

    fn open(&self, name: &str) -> io::Result<Box<dyn Line>> {
        Ok(Box::new(serial::open(name)?))
    }
}

/// No cable off Windows yet: the ports are listed and opened through Win32.
// Deferred: DEFERRED.md "The Slint overlay on a Mac"
#[cfg(not(windows))]
impl Ports for Usb {
    fn list(&self) -> Vec<String> {
        Vec::new()
    }

    fn open(&self, _: &str) -> io::Result<Box<dyn Line>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// The names of `known` that are in `present`, each once.
#[cfg(any(windows, test))]
fn here(known: Vec<String>, present: &[String]) -> Vec<String> {
    let mut out: Vec<String> = known
        .into_iter()
        .filter(|k| present.iter().any(|p| p.eq_ignore_ascii_case(k)))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The `CQ1 ` lines of one port.
pub struct Cable {
    line: Box<dyn Line>,
    buf: Vec<u8>,
    /// the rest of an overlong line is still coming: dropped at its newline
    skip: bool,
}

impl Cable {
    pub fn new(line: Box<dyn Line>) -> Cable {
        Cable {
            line,
            buf: Vec::new(),
            skip: false,
        }
    }

    /// One line out. The text holds the keys and the WiFi password in a `pair`,
    /// so it is wiped, and an error says nothing of it.
    pub fn send(&mut self, body: &Value) -> io::Result<()> {
        let text = Zeroizing::new(format!("{PREFIX}{body}\n"));
        if text.len() > LINE_MAX {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the line is over 1024 bytes",
            ));
        }
        self.line.write_all(text.as_bytes())?;
        self.line.flush()
    }

    /// The next object that `want` takes, or None when `within` runs out.
    /// Anything else (the boot log, another reply) is passed over.
    pub fn reply(
        &mut self,
        want: impl Fn(&Value) -> bool,
        within: Duration,
    ) -> io::Result<Option<Value>> {
        let until = Instant::now() + within;
        let mut chunk = [0u8; 256];
        loop {
            while let Some(end) = self.buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.buf.drain(..=end).collect();
                if std::mem::take(&mut self.skip) || line.len() > LINE_MAX {
                    continue;
                }
                if let Some(v) = parse(&line)
                    && want(&v)
                {
                    return Ok(Some(v));
                }
            }
            if self.buf.len() >= LINE_MAX {
                self.buf.clear();
                self.skip = true;
            }
            if Instant::now() >= until {
                return Ok(None);
            }
            match self.line.read(&mut chunk) {
                Ok(0) => std::thread::sleep(Duration::from_millis(2)),
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e),
            }
        }
    }
}

fn parse(line: &[u8]) -> Option<Value> {
    let json = line.trim_ascii_end().strip_prefix(PREFIX.as_bytes())?;
    serde_json::from_slice::<Value>(json)
        .ok()
        .filter(Value::is_object)
}

/// A COM port as the ESP32-S3 wants it.
#[cfg(windows)]
mod serial {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Devices::Communication::{
        COMMTIMEOUTS, DCB, NOPARITY, ONESTOPBIT, SetCommState, SetCommTimeouts,
    };
    use windows::Win32::Foundation::HANDLE;

    pub(super) fn settings() -> DCB {
        DCB {
            DCBlength: size_of::<DCB>() as u32,
            BaudRate: 115_200,
            // fBinary alone of the bit fields: DTR and RTS disabled, no flow
            // control
            _bitfield: 1,
            ByteSize: 8,
            Parity: NOPARITY,
            StopBits: ONESTOPBIT,
            // unused without flow control, but SetCommState refuses the pair
            // when the two are equal
            XonChar: 0x11,
            XoffChar: 0x13,
            ..Default::default()
        }
    }

    /// 115200 8N1 with DTR and RTS off (they reset the board), a read that
    /// returns within 50 ms and a write that gives up after a second.
    pub fn open(name: &str) -> io::Result<File> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(format!(r"\\.\{name}"))?;
        let h = HANDLE(file.as_raw_handle());
        let dcb = settings();
        // MAXDWORD twice: a read returns with what is there, else waits the
        // constant for the first byte
        let times = COMMTIMEOUTS {
            ReadIntervalTimeout: u32::MAX,
            ReadTotalTimeoutMultiplier: u32::MAX,
            ReadTotalTimeoutConstant: 50,
            WriteTotalTimeoutMultiplier: 0,
            WriteTotalTimeoutConstant: 1000,
        };
        // SAFETY: h is the open file's handle, and both structs outlive the
        // calls, which only read them.
        unsafe {
            SetCommState(h, &dcb)?;
            SetCommTimeouts(h, &times)?;
        }
        Ok(file)
    }
}

/// The two registry reads.
#[cfg(windows)]
mod reg {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW,
        RegEnumValueW, RegGetValueW, RegOpenKeyExW,
    };
    use windows::core::{HSTRING, PWSTR, w};

    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: a key this module opened, closed once.
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }

    fn open(parent: HKEY, sub: &str) -> Option<Key> {
        let mut out = HKEY::default();
        // SAFETY: the name outlives the call; out is a valid place for a key.
        let r = unsafe { RegOpenKeyExW(parent, &HSTRING::from(sub), None, KEY_READ, &raw mut out) };
        (r == ERROR_SUCCESS).then_some(Key(out))
    }

    fn subkeys(key: &Key) -> Vec<String> {
        let mut out = Vec::new();
        // a key's name is 255 characters at most
        let mut name = [0u16; 256];
        for i in 0.. {
            let mut len = name.len() as u32;
            // SAFETY: name holds len units; the rest are null, as allowed.
            let r = unsafe {
                RegEnumKeyExW(
                    key.0,
                    i,
                    Some(PWSTR(name.as_mut_ptr())),
                    &raw mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        out
    }

    fn text(units: &[u16]) -> String {
        let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    }

    /// Every `PortName` under Enum\USB's keys of `vendor`, present or not.
    pub fn espressif_ports(vendor: &str) -> Vec<String> {
        let Some(usb) = open(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Enum\USB") else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for device in subkeys(&usb) {
            if !device.to_ascii_uppercase().starts_with(vendor) {
                continue;
            }
            let Some(dev) = open(usb.0, &device) else {
                continue;
            };
            for instance in subkeys(&dev) {
                let mut buf = [0u16; 32];
                let mut bytes = size_of_val(&buf) as u32;
                // SAFETY: buf holds `bytes` bytes, and the names outlive the
                // call.
                let r = unsafe {
                    RegGetValueW(
                        dev.0,
                        &HSTRING::from(format!(r"{instance}\Device Parameters")),
                        w!("PortName"),
                        RRF_RT_REG_SZ,
                        None,
                        Some(buf.as_mut_ptr().cast()),
                        Some(&raw mut bytes),
                    )
                };
                if r == ERROR_SUCCESS {
                    out.push(text(&buf));
                }
            }
        }
        out
    }

    /// The ports that are here now.
    pub fn present_ports() -> Vec<String> {
        let Some(key) = open(HKEY_LOCAL_MACHINE, r"HARDWARE\DEVICEMAP\SERIALCOMM") else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut name_len = name.len() as u32;
            let mut data = [0u16; 32];
            let mut bytes = size_of_val(&data) as u32;
            // SAFETY: name holds name_len units and data holds `bytes` bytes.
            let r = unsafe {
                RegEnumValueW(
                    key.0,
                    i,
                    Some(PWSTR(name.as_mut_ptr())),
                    &raw mut name_len,
                    None,
                    None,
                    Some(data.as_mut_ptr().cast()),
                    Some(&raw mut bytes),
                )
            };
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(text(&data));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    /// A port that hands out `chunks` and keeps what is written.
    struct Chunks(VecDeque<Vec<u8>>, Arc<Mutex<Vec<u8>>>);

    impl Read for Chunks {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            let Some(mut c) = self.0.pop_front() else {
                return Ok(0);
            };
            let n = c.len().min(out.len());
            out[..n].copy_from_slice(&c[..n]);
            if n < c.len() {
                self.0.push_front(c.split_off(n));
            }
            Ok(n)
        }
    }

    impl Write for Chunks {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.1.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn cable(chunks: &[&[u8]]) -> (Cable, Arc<Mutex<Vec<u8>>>) {
        let written = Arc::new(Mutex::new(Vec::new()));
        let chunks = chunks.iter().map(|c| c.to_vec()).collect();
        (
            Cable::new(Box::new(Chunks(chunks, written.clone()))),
            written,
        )
    }

    const SOON: Duration = Duration::from_millis(50);

    fn a(v: &Value) -> bool {
        v["t"] == "a"
    }

    #[test]
    fn only_cq1_lines_of_the_wanted_type_come_out() {
        let long = [
            b"CQ1 ".as_slice(),
            &[b'x'; 3000],
            b"\nCQ1 {\"t\":\"a\",\"n\":3}\n",
        ]
        .concat();
        let (mut c, _) = cable(&[
            b"ESP-ROM:esp32s3\r\n{\"t\":\"a\",\"n\":0}\n xCQ1 {\"t\":\"a\"}\n",
            b"CQ1 not json\nCQ1 [1]\nCQ1 {\"t\":\"b\"}\nCQ1 {\"t\":\"a\",",
            b"\"n\":1}\r\nCQ1 {\"t\":\"a\",\"n\":2}\n",
            &long,
        ]);
        for n in 1..=3 {
            let v = c.reply(a, SOON).unwrap().expect("a line");
            assert_eq!(v["n"], n);
        }
        assert_eq!(c.reply(a, SOON).unwrap(), None);
    }

    #[test]
    fn a_line_out_is_prefixed_and_capped() {
        let (mut c, written) = cable(&[]);
        c.send(&json!({"t": "hello"})).unwrap();
        assert_eq!(
            written.lock().unwrap().as_slice(),
            b"CQ1 {\"t\":\"hello\"}\n"
        );
        assert!(c.send(&json!({"t": "x", "pad": "y".repeat(1024)})).is_err());
        assert_eq!(written.lock().unwrap().len(), 18);
    }

    #[cfg(windows)]
    #[test]
    fn the_port_settings_are_ones_windows_takes() {
        let d = serial::settings();
        assert_ne!(d.XonChar, d.XoffChar);
        // DTR and RTS off: they reset the board
        assert_eq!(d._bitfield, 1);
    }

    #[test]
    fn a_port_is_listed_only_while_it_is_here() {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            here(
                names(&["COM7", "COM3", "COM3", "COM9"]),
                &names(&["com3", "COM7", "COM1"])
            ),
            names(&["COM3", "COM7"])
        );
        assert!(here(names(&["COM3"]), &[]).is_empty());
    }
}
