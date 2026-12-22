//! Direct MIDI port access via `midir` (CoreMIDI / WinMM / ALSA).
//! The plugin can alternatively route through the host; this module is the
//! "direct" path needed for bidirectional editing and total recall.

use crossbeam_channel::{unbounded, Receiver, Sender};
use midir::{MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use parking_lot::Mutex;

pub fn list_inputs() -> Vec<String> {
    MidiInput::new("pulse-editor-scan")
        .map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).collect())
        .unwrap_or_default()
}

pub fn list_outputs() -> Vec<String> {
    MidiOutput::new("pulse-editor-scan")
        .map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).collect())
        .unwrap_or_default()
}

pub struct MidiIo {
    out: Mutex<Option<MidiOutputConnection>>,
    _inp: Mutex<Option<MidiInputConnection<()>>>,
    rx: Receiver<Vec<u8>>,
    tx: Sender<Vec<u8>>,
    pub out_name: Mutex<Option<String>>,
    pub in_name: Mutex<Option<String>>,
}

impl Default for MidiIo {
    fn default() -> Self {
        let (tx, rx) = unbounded();
        Self { out: Mutex::new(None), _inp: Mutex::new(None), rx, tx, out_name: Mutex::new(None), in_name: Mutex::new(None) }
    }
}

impl MidiIo {
    pub fn open_output(&self, name: &str) -> Result<(), String> {
        let m = MidiOutput::new("Pulse Editor").map_err(|e| e.to_string())?;
        let port = m.ports().into_iter().find(|p| m.port_name(p).as_deref() == Ok(name)).ok_or("output port not found")?;
        let conn = m.connect(&port, "Pulse Editor out").map_err(|e| e.to_string())?;
        *self.out.lock() = Some(conn);
        *self.out_name.lock() = Some(name.to_string());
        Ok(())
    }

    pub fn open_input(&self, name: &str) -> Result<(), String> {
        let mut m = MidiInput::new("Pulse Editor").map_err(|e| e.to_string())?;
        m.ignore(midir::Ignore::Time | midir::Ignore::ActiveSense);
        let port = m.ports().into_iter().find(|p| m.port_name(p).as_deref() == Ok(name)).ok_or("input port not found")?;
        let tx = self.tx.clone();
        let conn = m
            .connect(&port, "Pulse Editor in", move |_, msg, _| { let _ = tx.send(msg.to_vec()); }, ())
            .map_err(|e| e.to_string())?;
        *self._inp.lock() = Some(conn);
        *self.in_name.lock() = Some(name.to_string());
        Ok(())
    }

    pub fn close(&self) {
        *self.out.lock() = None;
        *self._inp.lock() = None;
        *self.out_name.lock() = None;
        *self.in_name.lock() = None;
    }

    /// Send raw bytes. Not for the audio thread (may block on the OS driver).
    pub fn send(&self, bytes: &[u8]) -> bool {
        match self.out.lock().as_mut() {
            Some(c) => c.send(bytes).is_ok(),
            None => false,
        }
    }

    pub fn send_cc(&self, channel: u8, cc: u8, value: u8) -> bool {
        self.send(&[0xB0 | (channel & 0x0F), cc & 0x7F, value & 0x7F])
    }

    /// Drain messages received from the Pulse since the last call.
    pub fn poll(&self) -> impl Iterator<Item = Vec<u8>> + '_ {
        self.rx.try_iter()
    }
}
