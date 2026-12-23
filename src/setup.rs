//! Device setup that lives outside the program: Global, CV/Gate (Pulse+) and
//! Polyphony (stack) parameters. Edited in the GUI's "Setup" window and sent /
//! requested as the corresponding SysEx dumps.

use crate::sysex::{CvGateParams, GlobalParams};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSetup {
    pub global: GlobalParams,
    pub cvgate: CvGateParams,
    /// Number of Pulses in the stack (1..=12).
    pub stack_count: u8,
    /// This unit's position in the stack (1..=stack_count).
    pub stack_position: u8,
    /// True once a dump of each kind was received from the hardware.
    pub global_known: bool,
    pub cvgate_known: bool,
    pub poly_known: bool,
}

impl Default for DeviceSetup {
    fn default() -> Self {
        Self {
            global: GlobalParams { startup_program: 0, master_tune: 64, control_x: 11, midi_channel: 1, device_id: 0 },
            cvgate: CvGateParams { channel: 0, cv_in_adjust: 64, cv_in_transpose: 36, gate_in_polarity: 0, gate_out_polarity: 2, cv_out_curve: 1, cv_out_adjust: 64, cv_out_offset: 64 },
            stack_count: 1,
            stack_position: 1,
            global_known: false,
            cvgate_known: false,
            poly_known: false,
        }
    }
}

/// Display helpers (manual Appendix C).
pub fn master_tune_hz(raw: u8) -> u16 {
    430 + (raw.clamp(54, 74) - 54) as u16
}
pub fn midi_channel_text(raw: u8) -> String {
    match raw {
        0 => "omni".into(),
        1..=16 => raw.to_string(),
        17 => "A.omni (arp out)".into(),
        18..=33 => format!("A.{} (arp out)", raw - 17),
        _ => format!("? {raw}"),
    }
}
pub const GATE_IN_POLARITY: [&str; 2] = ["up (positive)", "down (negative)"];
pub const GATE_OUT_POLARITY: [&str; 4] = ["5 V low", "12 V low", "5 V high", "12 V high"];
pub const CV_OUT_CURVE: [&str; 2] = ["log (Hz/V)", "lin (V/oct)"];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tune_and_channel_text() {
        assert_eq!(master_tune_hz(54), 430);
        assert_eq!(master_tune_hz(64), 440);
        assert_eq!(master_tune_hz(74), 450);
        assert_eq!(midi_channel_text(0), "omni");
        assert_eq!(midi_channel_text(18), "A.1 (arp out)");
    }
}
