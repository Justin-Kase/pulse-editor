//! Patch librarian: the 40 user slots (P.1–P.40) mirrored in the plugin,
//! `.syx` import/export, and a library folder browser.

use crate::spec::{NUM_PARAMS, PROGRAM_DUMP_LEN};
use crate::sysex::{self, ProgramData};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SLOTS: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub name: String,
    pub data: Vec<u8>,
}

impl Slot {
    pub fn new(name: impl Into<String>, data: &ProgramData) -> Self {
        Self { name: name.into(), data: data.to_vec() }
    }
    pub fn program(&self) -> ProgramData {
        let mut d = [0u8; NUM_PARAMS];
        for (i, b) in d.iter_mut().enumerate() {
            *b = self.data.get(i).copied().unwrap_or(0) & 0x7F;
        }
        d
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Library {
    pub slots: Vec<Option<Slot>>,
    /// Folder scanned for `.syx` files.
    pub folder: String,
}

impl Default for Library {
    fn default() -> Self {
        let folder = dirs_fallback().to_string_lossy().into_owned();
        Self { slots: vec![None; SLOTS], folder }
    }
}

fn dirs_fallback() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    home.join("Documents").join("Pulse Editor")
}

impl Library {
    pub fn slot(&self, i: usize) -> Option<&Slot> {
        self.slots.get(i).and_then(|s| s.as_ref())
    }
    pub fn set(&mut self, i: usize, slot: Option<Slot>) {
        if self.slots.len() < SLOTS {
            self.slots.resize(SLOTS, None);
        }
        if i < SLOTS {
            self.slots[i] = slot;
        }
    }
    /// Store a dump that arrived from the hardware (keeps an existing name).
    pub fn store_from_hardware(&mut self, program: u8, data: &ProgramData) {
        let i = program as usize;
        if i >= SLOTS {
            return;
        }
        let name = self.slot(i).map(|s| s.name.clone()).unwrap_or_else(|| format!("P.{:02}", i + 1));
        self.set(i, Some(Slot::new(name, data)));
    }

    /// Whole bank as a stream of Program Bulk Dumps (empty slots skipped).
    pub fn to_syx(&self, device_id: u8) -> Vec<u8> {
        let mut out = Vec::new();
        for (i, s) in self.slots.iter().enumerate() {
            if let Some(s) = s {
                out.extend(sysex::program_bulk_dump(device_id, i as u8, &s.program()));
            }
        }
        out
    }

    /// Merge every program found in a `.syx` file. Bulk dumps land in their
    /// slot; plain Program Dumps (edit-buffer) are appended to the first free
    /// slots. Returns how many were imported.
    pub fn import_syx(&mut self, bytes: &[u8], stem: &str) -> usize {
        let mut n = 0;
        let mut next_free = 0;
        for (program, bulk, data) in parse_syx(bytes) {
            let slot_i = if bulk && (program as usize) < SLOTS {
                program as usize
            } else {
                while next_free < SLOTS && self.slot(next_free).is_some() {
                    next_free += 1;
                }
                if next_free >= SLOTS {
                    break;
                }
                next_free
            };
            let name = if n == 0 && !stem.is_empty() { stem.to_string() } else { format!("{stem} {}", n + 1) };
            self.set(slot_i, Some(Slot::new(name, &data)));
            n += 1;
        }
        n
    }

    /// Counts Waldorf messages in a file that are *not* Pulse/Pulse+ (model ID `$0B`),
    /// e.g. Pulse 2 (`$16`). Their sound format is not published, so they cannot be converted.
    pub fn foreign_waldorf_messages(bytes: &[u8]) -> usize {
        bytes
            .split(|&b| b == 0xF7)
            .filter(|m| m.len() >= 3 && m[0] == 0xF0 && m[1] == 0x3E && m[2] != 0x0B)
            .count()
    }

    pub fn syx_files(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&self.folder)
            .map(|rd| {
                rd.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("syx")).unwrap_or(false))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    pub fn export_bank(&self, device_id: u8, name: &str) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(&self.folder)?;
        let path = Path::new(&self.folder).join(format!("{}.syx", sanitize(name)));
        std::fs::write(&path, self.to_syx(device_id))?;
        Ok(path)
    }

    pub fn export_patch(&self, device_id: u8, name: &str, data: &ProgramData) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(&self.folder)?;
        let path = Path::new(&self.folder).join(format!("{}.syx", sanitize(name)));
        std::fs::write(&path, sysex::program_dump(device_id, 0, data))?;
        Ok(path)
    }
}

fn sanitize(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect();
    let s = s.trim();
    if s.is_empty() { "patch".into() } else { s.to_string() }
}

/// Split a byte stream into SysEx messages and return every Pulse program found:
/// `(program number, is_bulk, data)`.
pub fn parse_syx(bytes: &[u8]) -> Vec<(u8, bool, ProgramData)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(start) = bytes[i..].iter().position(|&b| b == sysex::SOX).map(|p| p + i) {
        let Some(end) = bytes[start..].iter().position(|&b| b == sysex::EOX).map(|p| p + start) else { break };
        let msg = &bytes[start..=end];
        if msg.len() == PROGRAM_DUMP_LEN {
            match sysex::parse(msg, None) {
                Ok(sysex::Incoming::Program { program, data }) => out.push((program, false, data)),
                Ok(sysex::Incoming::ProgramBulk { program, data }) => out.push((program, true, data)),
                _ => {}
            }
        }
        i = end + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syx_roundtrip() {
        let mut lib = Library::default();
        let mut d = [0u8; NUM_PARAMS];
        for (i, b) in d.iter_mut().enumerate() { *b = (i as u8 * 3) & 0x7F; }
        lib.set(3, Some(Slot::new("Bass", &d)));
        lib.set(39, Some(Slot::new("Lead", &d)));
        let syx = lib.to_syx(0);
        assert_eq!(syx.len(), 2 * PROGRAM_DUMP_LEN);
        let mut lib2 = Library::default();
        assert_eq!(lib2.import_syx(&syx, "bank"), 2);
        assert_eq!(lib2.slot(3).unwrap().program(), d);
        assert_eq!(lib2.slot(39).unwrap().program(), d);
        assert!(lib2.slot(0).is_none());
    }

    #[test]
    fn edit_buffer_dumps_fill_free_slots() {
        let d = [1u8; NUM_PARAMS];
        let mut bytes = sysex::program_dump(0, 0, &d);
        bytes.extend(sysex::program_dump(0, 0, &d));
        let mut lib = Library::default();
        lib.set(0, Some(Slot::new("taken", &d)));
        assert_eq!(lib.import_syx(&bytes, "x"), 2);
        assert!(lib.slot(1).is_some() && lib.slot(2).is_some());
    }
}
