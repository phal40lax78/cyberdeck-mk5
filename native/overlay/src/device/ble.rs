// The Bluetooth carrier (docs/desk-device-spec.md 6.1) through WinRT: the PC
// is the central. [find] hears the device by its name and service, [connect]
// opens the service with no pairing, and [Conn] is the bytes both ways, cut
// into packets (packets.rs).
//
// WinRT's calls have no limit of their own, so each is waited for with one
// ([wait]). Its events come on its own threads and touch only [Inbox].

use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
    BluetoothLEScanningMode,
};
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
    GattCommunicationStatus, GattDeviceService, GattSession, GattValueChangedEventArgs,
};
use windows::Devices::Bluetooth::{
    BluetoothAdapter, BluetoothAddressType, BluetoothCacheMode, BluetoothConnectionStatus,
    BluetoothLEDevice, BluetoothLEPreferredConnectionParameters,
    BluetoothLEPreferredConnectionParametersRequest,
};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};
use windows::core::{GUID, Ref, RuntimeType};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

pub use super::btaddr::{parse, text_of};

use super::Stop;
use super::packets::{self, Cutter, Joiner};
use super::tcp::{TICK, WRITE_LIMIT};

const SERVICE: GUID = GUID::from_u128(0x445ac63d_253a_49c7_b55b_7c58443ddd35);
/// what the PC writes, and what the device notifies
const RX: GUID = GUID::from_u128(0x445ac63e_253a_49c7_b55b_7c58443ddd35);
const TX: GUID = GUID::from_u128(0x445ac63f_253a_49c7_b55b_7c58443ddd35);

/// One step of a connect.
const STEP: Duration = Duration::from_secs(5);
/// Once a device that is not the known one is heard, the known one has this
/// long to be heard too.
const KNOWN_FIRST: Duration = Duration::from_secs(1);

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What `op` gives, within `limit`.
fn wait<T: RuntimeType + 'static>(op: IAsyncOperation<T>, limit: Duration) -> io::Result<T> {
    let (tx, rx) = mpsc::channel();
    op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = tx.send(());
        Ok(())
    }))?;
    if rx.recv_timeout(limit).is_err() {
        let _ = op.Cancel();
        return Err(io::ErrorKind::TimedOut.into());
    }
    Ok(op.GetResults()?)
}

fn reached(status: GattCommunicationStatus) -> io::Result<()> {
    if status == GattCommunicationStatus::Success {
        return Ok(());
    }
    Err(io::Error::other(format!("bluetooth: status {}", status.0)))
}

/// Whether this PC has a Bluetooth radio.
pub fn radio() -> bool {
    BluetoothAdapter::GetDefaultAsync()
        .map_err(io::Error::from)
        .and_then(|op| wait(op, STEP))
        .is_ok()
}

/// A device heard.
#[derive(Clone, Copy)]
pub struct Found {
    pub addr: u64,
    kind: BluetoothAddressType,
}

#[derive(Default)]
struct Heard {
    named: bool,
    serves: bool,
    kind: BluetoothAddressType,
}

type All = Mutex<HashMap<u64, Heard>>;

fn hear(
    all: &All,
    name: &str,
    e: &BluetoothLEAdvertisementReceivedEventArgs,
) -> windows::core::Result<()> {
    let ad = e.Advertisement()?;
    let named = ad.LocalName()?.to_string_lossy() == name;
    let serves = ad.ServiceUuids()?.into_iter().any(|u| u == SERVICE);
    if named || serves {
        let (addr, kind) = (e.BluetoothAddress()?, e.BluetoothAddressType());
        let mut all = locked(all);
        // the name and the service come in two packets
        let h = all.entry(addr).or_default();
        h.named |= named;
        h.serves |= serves;
        h.kind = kind.unwrap_or_default();
    }
    Ok(())
}

/// The device called `name` that carries the service, `known` before any
/// other and none that `skip` has: None when `limit` or a stop came first.
pub fn find(
    name: &str,
    known: Option<u64>,
    skip: impl Fn(u64) -> bool,
    limit: Duration,
    stop: &Stop,
) -> io::Result<Option<Found>> {
    let all = Arc::new(All::default());
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    // the name is in the answer to an active scan
    watcher.SetScanningMode(BluetoothLEScanningMode::Active)?;
    let (into, called) = (all.clone(), name.to_string());
    let token = watcher.Received(&TypedEventHandler::new(
        move |_, e: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
            e.as_ref().map_or(Ok(()), |e| hear(&into, &called, e))
        },
    ))?;
    watcher.Start()?;
    let begun = Instant::now();
    let mut other: Option<(Instant, Found)> = None;
    let found = loop {
        let whole: Vec<Found> = locked(&all)
            .iter()
            .filter(|(addr, h)| h.named && h.serves && !skip(**addr))
            .map(|(addr, h)| Found {
                addr: *addr,
                kind: h.kind,
            })
            .collect();
        if let Some(f) = whole.iter().find(|f| Some(f.addr) == known) {
            break Some(*f);
        }
        if let Some(f) = whole.first() {
            let (at, f) = *other.get_or_insert((Instant::now(), *f));
            if known.is_none() || at.elapsed() >= KNOWN_FIRST {
                break Some(f);
            }
        }
        if begun.elapsed() >= limit || stop.fired() {
            break None;
        }
        std::thread::sleep(TICK);
    };
    let _ = watcher.RemoveReceived(token);
    let _ = watcher.Stop();
    Ok(found)
}

/// What has come and has not been read.
#[derive(Default)]
struct Inbox {
    bytes: VecDeque<u8>,
    joiner: Joiner,
    /// a packet broke a rule
    broken: bool,
    /// the device is gone, or this side is done
    closed: bool,
}

type Shared = Arc<(Mutex<Inbox>, Condvar)>;

fn close(inbox: &Shared) {
    locked(&inbox.0).closed = true;
    inbox.1.notify_all();
}

fn arrived(inbox: &Shared, e: &GattValueChangedEventArgs) -> windows::core::Result<()> {
    let reader = DataReader::FromBuffer(&e.CharacteristicValue()?)?;
    let mut packet = vec![0u8; reader.UnconsumedBufferLength()? as usize];
    reader.ReadBytes(&mut packet)?;
    let mut i = locked(&inbox.0);
    if !i.broken {
        match i.joiner.take(&packet) {
            Ok(b) => i.bytes.extend(b),
            Err(_) => i.broken = true,
        }
    }
    drop(i);
    inbox.1.notify_all();
    Ok(())
}

/// What Windows holds of the connection. It lets go of the device once all of
/// it is closed, so a connect that fails half way closes what it has.
struct Link {
    dev: BluetoothLEDevice,
    session: Option<GattSession>,
    service: Option<GattDeviceService>,
    /// asks for a short interval for as long as it lives (Windows 11)
    _fast: Option<BluetoothLEPreferredConnectionParametersRequest>,
}

impl Drop for Link {
    fn drop(&mut self) {
        if let Some(s) = &self.service {
            let _ = s.Close();
        }
        if let Some(s) = &self.session {
            let _ = s.SetMaintainConnection(false);
            let _ = s.Close();
        }
        let _ = self.dev.Close();
    }
}

struct Out {
    /// None once shut
    link: Option<Link>,
    rx: GattCharacteristic,
    tx: GattCharacteristic,
    token: i64,
    cutter: Cutter,
    limit: Duration,
}

/// A connection; a clone is the same one.
#[derive(Clone)]
pub struct Conn {
    inbox: Shared,
    out: Arc<Mutex<Out>>,
}

fn characteristic(s: &GattDeviceService, id: GUID) -> io::Result<GattCharacteristic> {
    let op = s.GetCharacteristicsForUuidWithCacheModeAsync(id, BluetoothCacheMode::Uncached)?;
    let got = wait(op, STEP)?;
    reached(got.Status()?)?;
    Ok(got.Characteristics()?.GetAt(0)?)
}

/// Connected, with the device's notifications on: it takes that as the start
/// of the handshake's time.
pub fn connect(f: Found) -> io::Result<Conn> {
    let dev = wait(
        BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(f.addr, f.kind)?,
        STEP,
    )?;
    let mut link = Link {
        dev,
        session: None,
        service: None,
        _fast: None,
    };
    let session = wait(
        GattSession::FromDeviceIdAsync(&link.dev.BluetoothDeviceId()?)?,
        STEP,
    )?;
    link.session = Some(session.clone());
    session.SetMaintainConnection(true)?;
    // All of them: asked for the one by its id, Windows 11 answers "The device
    // does not recognize the command" (0x80070016).
    let op = link
        .dev
        .GetGattServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)?;
    let got = wait(op, STEP)?;
    reached(got.Status()?)?;
    let service = got
        .Services()?
        .into_iter()
        .find(|s| s.Uuid().is_ok_and(|u| u == SERVICE))
        .ok_or_else(|| io::Error::other("bluetooth: the service is not there"))?;
    link.service = Some(service.clone());
    link._fast = BluetoothLEPreferredConnectionParameters::ThroughputOptimized()
        .and_then(|p| link.dev.RequestPreferredConnectionParameters(&p))
        .ok();
    let (rx, tx) = (characteristic(&service, RX)?, characteristic(&service, TX)?);

    let inbox = Shared::default();
    let gone = inbox.clone();
    link.dev.ConnectionStatusChanged(&TypedEventHandler::new(
        move |d: Ref<BluetoothLEDevice>, _| {
            let up = d.as_ref().and_then(|d| d.ConnectionStatus().ok());
            if up != Some(BluetoothConnectionStatus::Connected) {
                close(&gone);
            }
            Ok(())
        },
    ))?;
    let into = inbox.clone();
    let token = tx.ValueChanged(&TypedEventHandler::new(
        move |_, e: Ref<GattValueChangedEventArgs>| {
            e.as_ref().map_or(Ok(()), |e| arrived(&into, e))
        },
    ))?;
    let op = tx.WriteClientCharacteristicConfigurationDescriptorAsync(
        GattClientCharacteristicConfigurationDescriptorValue::Notify,
    )?;
    reached(wait(op, STEP)?)?;
    Ok(Conn {
        inbox,
        out: Arc::new(Mutex::new(Out {
            link: Some(link),
            rx,
            tx,
            token,
            cutter: Cutter::default(),
            limit: WRITE_LIMIT,
        })),
    })
}

impl Conn {
    /// One whole frame, each packet once the one before it is answered.
    pub fn send(&self, frame: &[u8]) -> io::Result<()> {
        let mut out = locked(&self.out);
        let Some(session) = out.link.as_ref().and_then(|l| l.session.as_ref()) else {
            return Err(io::ErrorKind::NotConnected.into());
        };
        // Windows settles the size after the connect, so it is asked each time
        let room = packets::room(session.MaxPduSize()?.into());
        let limit = out.limit;
        for packet in out.cutter.cut(frame, room) {
            let w = DataWriter::new()?;
            w.WriteBytes(&packet)?;
            let op = out.rx.WriteValueWithResultAsync(&w.DetachBuffer()?)?;
            reached(wait(op, limit)?.Status()?)?;
        }
        Ok(())
    }

    /// As a socket's read: `WouldBlock` after a [TICK] with nothing, 0 once the
    /// connection is over and what had come is read.
    pub fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let quiet = |i: &mut Inbox| i.bytes.is_empty() && !i.broken && !i.closed;
        let (mut i, _) = self
            .inbox
            .1
            .wait_timeout_while(locked(&self.inbox.0), TICK, quiet)
            .unwrap_or_else(PoisonError::into_inner);
        if !i.bytes.is_empty() {
            let n = buf.len().min(i.bytes.len());
            for (to, b) in buf.iter_mut().zip(i.bytes.drain(..n)) {
                *to = b;
            }
            Ok(n)
        } else if i.broken {
            Err(io::Error::other("a bluetooth packet out of step"))
        } else if i.closed {
            Ok(0)
        } else {
            Err(io::ErrorKind::WouldBlock.into())
        }
    }

    pub fn write_limit(&self, limit: Duration) {
        locked(&self.out).limit = limit;
    }

    pub fn shut(&self) {
        close(&self.inbox);
        let mut out = locked(&self.out);
        if let Some(link) = out.link.take() {
            let _ = out.tx.RemoveValueChanged(out.token);
            drop(link);
        }
    }
}
