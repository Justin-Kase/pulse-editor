//! Single source of truth for every Pulse program parameter: CC number,
//! Program Dump byte offset, raw range and display mapping.
//! Derived from the Pulse User's Manual v2.0, Appendix B/C
//! (see docs/midi-implementation.md). Do not edit by hand without updating the doc.

/// Number of program parameters (dump bytes 6..=73).
pub const NUM_PARAMS: usize = 68;
/// First dump byte that carries a parameter.
pub const DUMP_FIRST: usize = 6;
/// Byte 74 is reserved, 75 checksum, 76 EOX. Total Program Dump length.
pub const PROGRAM_DUMP_LEN: usize = 77;

pub const MOD_SOURCES: [&str; 16] = [
    "Off", "LFO1", "LFO1*Modwheel", "LFO1*Aftertouch", "LFO2", "LFO2*Env1", "Envelope 1", "Envelope 2",
    "Velocity", "Keytrack", "Pitch Follow", "Pitchbend", "Modwheel", "Aftertouch", "Breath Ctrl", "Control X",
];

pub const MOD_DESTS: [&str; 16] = [
    "Pitch", "Osc1 Pitch", "Osc2 Pitch", "Osc3 Pitch", "Pulsewidth 1", "Pulsewidth 2", "Osc1 Level", "Osc2 Level",
    "Osc3 Level", "Noise Level", "Cutoff", "Resonance", "Volume", "Panning", "LFO1 Speed", "Mod1 Amount",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// raw 0..=127 shown as-is
    Unipolar,
    /// raw 0..=127 shown as raw-64 (-64..=+63)
    Bipolar,
    /// raw 0..=127 shown as raw-64 but clamped to the manual's -32..=+31 (osc fine tune)
    Bipolar32,
    /// raw 16..=112 shown as raw-64 (-48..=+48)
    Semitone,
    /// raw 0..=127 shown L64..C..R63
    Pan,
    /// raw 0..=15, label from MOD_SOURCES
    ModSource,
    /// raw 0..=15, label from MOD_DESTS
    ModDest,
    /// raw min..=max shown as-is
    Range(u8, u8),
    /// raw min..=max shown as raw+1 (arp range 1..10)
    RangePlusOne(u8, u8),
    /// raw 0..labels.len()-1, label from `labels`
    Enum,
}

#[derive(Debug, Clone, Copy)]
pub struct ParamSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub cc: u8,
    pub dump_byte: usize,
    pub kind: Kind,
    pub labels: &'static [&'static str],
}

impl ParamSpec {
    /// Inclusive raw (7-bit) range the Pulse accepts for this parameter.
    pub fn raw_range(&self) -> (u8, u8) {
        match self.kind {
            Kind::Unipolar | Kind::Bipolar | Kind::Bipolar32 | Kind::Pan => (0, 127),
            Kind::Semitone => (16, 112),
            Kind::ModSource | Kind::ModDest => (0, 15),
            Kind::Range(a, b) | Kind::RangePlusOne(a, b) => (a, b),
            Kind::Enum => (0, (self.labels.len() - 1) as u8),
        }
    }

    /// Sensible init value (matches a neutral patch: osc levels up, others centred/off).
    pub fn default_raw(&self) -> u8 {
        match self.kind {
            Kind::Bipolar | Kind::Bipolar32 | Kind::Semitone | Kind::Pan => 64,
            Kind::Unipolar => match self.id {
                "osc1_level" | "volume" | "cutoff" | "env1_sustain" | "env2_sustain" => 127,
                "osc1_pw" | "osc2_pw" => 127,
                "arp_tempo" => 73,
                _ => 0,
            },
            Kind::Range(_, _) => match self.id {
                "pitchbend_scale" => 2,
                _ => 0,
            },
            _ => 0,
        }
    }

    pub fn index(&self) -> usize {
        self.dump_byte - DUMP_FIRST
    }

    /// Human readable display for a raw value.
    pub fn display(&self, raw: u8) -> String {
        match self.kind {
            Kind::Unipolar | Kind::Range(_, _) => raw.to_string(),
            Kind::RangePlusOne(_, _) => (raw + 1).to_string(),
            Kind::Bipolar | Kind::Bipolar32 | Kind::Semitone => format!("{:+}", raw as i16 - 64),
            Kind::Pan => match raw as i16 - 64 {
                0 => "C".into(),
                v if v < 0 => format!("L{}", -v),
                v => format!("R{}", v),
            },
            Kind::ModSource => MOD_SOURCES[(raw as usize).min(15)].to_string(),
            Kind::ModDest => MOD_DESTS[(raw as usize).min(15)].to_string(),
            Kind::Enum => self.labels.get(raw as usize).unwrap_or(&"?").to_string(),
        }
    }
}

impl ParamSpec {
    /// Inverse of `display`: parse user text back to a raw value.
    pub fn parse(&self, text: &str) -> Option<u8> {
        let t = text.trim();
        let (lo, hi) = self.raw_range();
        let raw: i32 = match self.kind {
            Kind::Unipolar | Kind::Range(_, _) => t.parse().ok()?,
            Kind::RangePlusOne(_, _) => t.parse::<i32>().ok()? - 1,
            Kind::Bipolar | Kind::Bipolar32 | Kind::Semitone => t.trim_start_matches('+').parse::<i32>().ok()? + 64,
            Kind::Pan => {
                let u = t.to_ascii_uppercase();
                if u == "C" { 64 }
                else if let Some(n) = u.strip_prefix('L') { 64 - n.parse::<i32>().ok()? }
                else if let Some(n) = u.strip_prefix('R') { 64 + n.parse::<i32>().ok()? }
                else { t.parse::<i32>().ok()? }
            }
            Kind::ModSource => MOD_SOURCES.iter().position(|l| l.eq_ignore_ascii_case(t)).map(|i| i as i32).or_else(|| t.parse().ok())?,
            Kind::ModDest => MOD_DESTS.iter().position(|l| l.eq_ignore_ascii_case(t)).map(|i| i as i32).or_else(|| t.parse().ok())?,
            Kind::Enum => self.labels.iter().position(|l| l.eq_ignore_ascii_case(t)).map(|i| i as i32).or_else(|| t.parse().ok())?,
        };
        Some(raw.clamp(lo as i32, hi as i32) as u8)
    }
}

pub const PARAMS: [ParamSpec; NUM_PARAMS] = [
    ParamSpec { id: "osc1_semitone", name: "Osc1 Semitone", cc: 32, dump_byte: 6, kind: Kind::Semitone, labels: &[] },
    ParamSpec { id: "osc1_tune", name: "Osc1 Tune", cc: 33, dump_byte: 7, kind: Kind::Bipolar32, labels: &[] },
    ParamSpec { id: "osc1_shape", name: "Osc1 Shape", cc: 34, dump_byte: 8, kind: Kind::Enum, labels: &["Pulse", "Sawtooth", "Triangle"] },
    ParamSpec { id: "osc1_pw", name: "Osc1 PW", cc: 35, dump_byte: 9, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "osc2_semitone", name: "Osc2 Semitone", cc: 36, dump_byte: 10, kind: Kind::Semitone, labels: &[] },
    ParamSpec { id: "osc2_tune", name: "Osc2 Tune", cc: 37, dump_byte: 11, kind: Kind::Bipolar32, labels: &[] },
    ParamSpec { id: "osc2_shape", name: "Osc2 Shape", cc: 38, dump_byte: 12, kind: Kind::Enum, labels: &["Pulse", "Sawtooth", "Triangle", "Cross Mod"] },
    ParamSpec { id: "osc2_pw", name: "Osc2 PW", cc: 39, dump_byte: 13, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "osc2_keytrack", name: "Osc2 Keytrack", cc: 40, dump_byte: 14, kind: Kind::Enum, labels: &["Off", "On"] },
    ParamSpec { id: "osc2_sync", name: "Osc2 Sync", cc: 41, dump_byte: 15, kind: Kind::Enum, labels: &["Off", "On"] },
    ParamSpec { id: "osc3_semitone", name: "Osc3 Semitone", cc: 42, dump_byte: 16, kind: Kind::Semitone, labels: &[] },
    ParamSpec { id: "osc3_tune", name: "Osc3 Tune", cc: 43, dump_byte: 17, kind: Kind::Bipolar32, labels: &[] },
    ParamSpec { id: "osc3_shape", name: "Osc3 Shape", cc: 44, dump_byte: 18, kind: Kind::Enum, labels: &["Pulse", "Sawtooth", "Triangle"] },
    ParamSpec { id: "osc1_level", name: "Osc1 Level", cc: 45, dump_byte: 19, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "osc2_level", name: "Osc2 Level", cc: 46, dump_byte: 20, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "osc3_level", name: "Osc3 Level", cc: 47, dump_byte: 21, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "noise_level", name: "Noise Level", cc: 48, dump_byte: 22, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "lfo1_speed", name: "LFO1 Speed", cc: 24, dump_byte: 23, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "lfo1_shape", name: "LFO1 Shape", cc: 25, dump_byte: 24, kind: Kind::Enum, labels: &["Sine", "Triangle", "Sawtooth", "Pulse", "S&H", "Triangle Sync", "Sawtooth Sync", "Pulse Sync"] },
    ParamSpec { id: "lfo2_speed", name: "LFO2 Speed", cc: 26, dump_byte: 25, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "lfo2_delay", name: "LFO2 Delay", cc: 27, dump_byte: 26, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "env1_attack", name: "Env1 Attack", cc: 14, dump_byte: 27, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "env1_decay", name: "Env1 Decay", cc: 15, dump_byte: 28, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "env1_sustain", name: "Env1 Sustain", cc: 16, dump_byte: 29, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "env1_release", name: "Env1 Release", cc: 17, dump_byte: 30, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "env1_keytrack", name: "Env1 Keytrack", cc: 28, dump_byte: 31, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "env1_trigger", name: "Env1 Trigger", cc: 29, dump_byte: 32, kind: Kind::Enum, labels: &["Single 1", "Single 2", "Retrigger 1", "Retrigger 2"] },
    ParamSpec { id: "env2_attack", name: "Env2 Attack", cc: 18, dump_byte: 33, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "env2_decay", name: "Env2 Decay", cc: 19, dump_byte: 34, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "env2_sustain", name: "Env2 Sustain", cc: 20, dump_byte: 35, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "env2_release", name: "Env2 Release", cc: 21, dump_byte: 36, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "env2_keytrack", name: "Env2 Keytrack", cc: 30, dump_byte: 37, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "env2_trigger", name: "Env2 Trigger", cc: 31, dump_byte: 38, kind: Kind::Enum, labels: &["Single 1", "Single 2", "Retrigger 1", "Retrigger 2"] },
    ParamSpec { id: "pitch_mod_amount", name: "Pitch Mod Amount", cc: 61, dump_byte: 39, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "pitch_mod_source", name: "Pitch Mod Source", cc: 60, dump_byte: 40, kind: Kind::ModSource, labels: &[] },
    ParamSpec { id: "portamento_time", name: "Portamento Time", cc: 5, dump_byte: 41, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "portamento_mode", name: "Portamento Mode", cc: 62, dump_byte: 42, kind: Kind::Enum, labels: &["Normal", "Legato"] },
    ParamSpec { id: "pitchbend_scale", name: "Pitchbend Scale", cc: 63, dump_byte: 43, kind: Kind::Range(0, 24), labels: &[] },
    ParamSpec { id: "mod1_source", name: "Mod1 Source", cc: 108, dump_byte: 44, kind: Kind::ModSource, labels: &[] },
    ParamSpec { id: "mod1_amount", name: "Mod1 Amount", cc: 109, dump_byte: 45, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "mod1_dest", name: "Mod1 Destination", cc: 110, dump_byte: 46, kind: Kind::ModDest, labels: &[] },
    ParamSpec { id: "mod2_source", name: "Mod2 Source", cc: 111, dump_byte: 47, kind: Kind::ModSource, labels: &[] },
    ParamSpec { id: "mod2_amount", name: "Mod2 Amount", cc: 112, dump_byte: 48, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "mod2_dest", name: "Mod2 Destination", cc: 113, dump_byte: 49, kind: Kind::ModDest, labels: &[] },
    ParamSpec { id: "mod3_source", name: "Mod3 Source", cc: 114, dump_byte: 50, kind: Kind::ModSource, labels: &[] },
    ParamSpec { id: "mod3_amount", name: "Mod3 Amount", cc: 115, dump_byte: 51, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "mod3_dest", name: "Mod3 Destination", cc: 116, dump_byte: 52, kind: Kind::ModDest, labels: &[] },
    ParamSpec { id: "mod4_source", name: "Mod4 Source", cc: 117, dump_byte: 53, kind: Kind::ModSource, labels: &[] },
    ParamSpec { id: "mod4_amount", name: "Mod4 Amount", cc: 118, dump_byte: 54, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "mod4_dest", name: "Mod4 Destination", cc: 119, dump_byte: 55, kind: Kind::ModDest, labels: &[] },
    ParamSpec { id: "arp_active", name: "Arp Active", cc: 102, dump_byte: 56, kind: Kind::Enum, labels: &["Off", "On", "Hold"] },
    ParamSpec { id: "arp_range", name: "Arp Range", cc: 103, dump_byte: 57, kind: Kind::RangePlusOne(0, 9), labels: &[] },
    ParamSpec { id: "arp_clock", name: "Arp Clock", cc: 104, dump_byte: 58, kind: Kind::Range(0, 31), labels: &[] },
    ParamSpec { id: "arp_tempo", name: "Arp Tempo", cc: 105, dump_byte: 59, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "arp_mode", name: "Arp Mode", cc: 106, dump_byte: 60, kind: Kind::Enum, labels: &["Up", "Down", "Alternating", "Random", "Assign Up", "Assign Down", "Assign Alt"] },
    ParamSpec { id: "cutoff", name: "Cutoff", cc: 50, dump_byte: 61, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "cutoff_keytrack", name: "Cutoff Keytrack", cc: 51, dump_byte: 62, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "cutoff_env1_sens", name: "Cutoff Env1 Sens", cc: 52, dump_byte: 63, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "cutoff_velo_sens", name: "Cutoff Velo Sens", cc: 53, dump_byte: 64, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "cutoff_mod_source", name: "Cutoff Mod Source", cc: 54, dump_byte: 65, kind: Kind::ModSource, labels: &[] },
    ParamSpec { id: "cutoff_mod_amount", name: "Cutoff Mod Amount", cc: 55, dump_byte: 66, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "resonance", name: "Resonance", cc: 56, dump_byte: 67, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "volume", name: "Volume", cc: 57, dump_byte: 68, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "volume_velo_sens", name: "Volume Velo Sens", cc: 58, dump_byte: 69, kind: Kind::Bipolar, labels: &[] },
    ParamSpec { id: "panning", name: "Panning", cc: 10, dump_byte: 70, kind: Kind::Pan, labels: &[] },
    ParamSpec { id: "ext_level", name: "External Level (Pulse+)", cc: 49, dump_byte: 71, kind: Kind::Unipolar, labels: &[] },
    ParamSpec { id: "cv2_source", name: "CV2 Source (Pulse+)", cc: 22, dump_byte: 72, kind: Kind::ModSource, labels: &[] },
    ParamSpec { id: "cv2_amount", name: "CV2 Amount (Pulse+)", cc: 23, dump_byte: 73, kind: Kind::Bipolar, labels: &[] },
];

/// Lookup by CC number.
pub fn by_cc(cc: u8) -> Option<&'static ParamSpec> {
    PARAMS.iter().find(|p| p.cc == cc)
}

/// Lookup by Program Dump byte offset.
pub fn by_dump_byte(b: usize) -> Option<&'static ParamSpec> {
    PARAMS.get(b.wrapping_sub(DUMP_FIRST))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn dump_bytes_are_contiguous() {
        for (i, p) in PARAMS.iter().enumerate() {
            assert_eq!(p.dump_byte, DUMP_FIRST + i, "{}", p.id);
        }
    }

    #[test]
    fn ccs_are_unique_and_in_pulse_ranges() {
        let mut seen = HashSet::new();
        for p in PARAMS.iter() {
            assert!(seen.insert(p.cc), "duplicate cc {}", p.cc);
            let ok = p.cc == 5 || p.cc == 10 || (14..=63).contains(&p.cc) || (102..=119).contains(&p.cc);
            assert!(ok, "{} cc {} outside manual's ranges", p.id, p.cc);
        }
    }

    #[test]
    fn display_mapping() {
        let semi = by_cc(32).unwrap();
        assert_eq!(semi.display(16), "-48");
        assert_eq!(semi.display(112), "+48");
        assert_eq!(by_cc(10).unwrap().display(0), "L64");
        assert_eq!(by_cc(10).unwrap().display(127), "R63");
        assert_eq!(by_cc(103).unwrap().display(9), "10");
        assert_eq!(by_cc(25).unwrap().display(4), "S&H");
        assert_eq!(by_cc(108).unwrap().display(15), "Control X");
    }

    #[test]
    fn parse_inverts_display() {
        for p in PARAMS.iter() {
            let (lo, hi) = p.raw_range();
            for raw in lo..=hi {
                assert_eq!(p.parse(&p.display(raw)), Some(raw), "{} raw {}", p.id, raw);
            }
        }
    }
}
