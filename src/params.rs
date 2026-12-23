//! nih-plug parameter set: one IntParam per Pulse program parameter (raw 7-bit
//! value, formatted with the manual's display mapping), plus plugin settings.

use crate::spec::{self, ParamSpec};
use nih_plug::prelude::*;
use std::sync::Arc;

fn make(s: &'static ParamSpec) -> IntParam {
    let (lo, hi) = s.raw_range();
    IntParam::new(s.name, s.default_raw() as i32, IntRange::Linear { min: lo as i32, max: hi as i32 })
        .with_value_to_string(Arc::new(move |v| s.display(v.clamp(0, 127) as u8)))
        .with_string_to_value(Arc::new(move |t| s.parse(t).map(|r| r as i32)))
}

#[derive(Params)]
pub struct PulseParams {
    /// MIDI channel used for CC out / in (1..=16).
    #[id = "midi_channel"]
    pub midi_channel: IntParam,
    /// SysEx device ID (0..=126).
    #[id = "device_id"]
    pub device_id: IntParam,
    /// Also emit CCs on the host's MIDI output (in addition to / instead of the direct port).
    #[id = "host_midi_out"]
    pub host_midi_out: BoolParam,

    #[id = "osc1_semitone"]
    pub osc1_semitone: IntParam,
    #[id = "osc1_tune"]
    pub osc1_tune: IntParam,
    #[id = "osc1_shape"]
    pub osc1_shape: IntParam,
    #[id = "osc1_pw"]
    pub osc1_pw: IntParam,
    #[id = "osc2_semitone"]
    pub osc2_semitone: IntParam,
    #[id = "osc2_tune"]
    pub osc2_tune: IntParam,
    #[id = "osc2_shape"]
    pub osc2_shape: IntParam,
    #[id = "osc2_pw"]
    pub osc2_pw: IntParam,
    #[id = "osc2_keytrack"]
    pub osc2_keytrack: IntParam,
    #[id = "osc2_sync"]
    pub osc2_sync: IntParam,
    #[id = "osc3_semitone"]
    pub osc3_semitone: IntParam,
    #[id = "osc3_tune"]
    pub osc3_tune: IntParam,
    #[id = "osc3_shape"]
    pub osc3_shape: IntParam,
    #[id = "osc1_level"]
    pub osc1_level: IntParam,
    #[id = "osc2_level"]
    pub osc2_level: IntParam,
    #[id = "osc3_level"]
    pub osc3_level: IntParam,
    #[id = "noise_level"]
    pub noise_level: IntParam,
    #[id = "lfo1_speed"]
    pub lfo1_speed: IntParam,
    #[id = "lfo1_shape"]
    pub lfo1_shape: IntParam,
    #[id = "lfo2_speed"]
    pub lfo2_speed: IntParam,
    #[id = "lfo2_delay"]
    pub lfo2_delay: IntParam,
    #[id = "env1_attack"]
    pub env1_attack: IntParam,
    #[id = "env1_decay"]
    pub env1_decay: IntParam,
    #[id = "env1_sustain"]
    pub env1_sustain: IntParam,
    #[id = "env1_release"]
    pub env1_release: IntParam,
    #[id = "env1_keytrack"]
    pub env1_keytrack: IntParam,
    #[id = "env1_trigger"]
    pub env1_trigger: IntParam,
    #[id = "env2_attack"]
    pub env2_attack: IntParam,
    #[id = "env2_decay"]
    pub env2_decay: IntParam,
    #[id = "env2_sustain"]
    pub env2_sustain: IntParam,
    #[id = "env2_release"]
    pub env2_release: IntParam,
    #[id = "env2_keytrack"]
    pub env2_keytrack: IntParam,
    #[id = "env2_trigger"]
    pub env2_trigger: IntParam,
    #[id = "pitch_mod_amount"]
    pub pitch_mod_amount: IntParam,
    #[id = "pitch_mod_source"]
    pub pitch_mod_source: IntParam,
    #[id = "portamento_time"]
    pub portamento_time: IntParam,
    #[id = "portamento_mode"]
    pub portamento_mode: IntParam,
    #[id = "pitchbend_scale"]
    pub pitchbend_scale: IntParam,
    #[id = "mod1_source"]
    pub mod1_source: IntParam,
    #[id = "mod1_amount"]
    pub mod1_amount: IntParam,
    #[id = "mod1_dest"]
    pub mod1_dest: IntParam,
    #[id = "mod2_source"]
    pub mod2_source: IntParam,
    #[id = "mod2_amount"]
    pub mod2_amount: IntParam,
    #[id = "mod2_dest"]
    pub mod2_dest: IntParam,
    #[id = "mod3_source"]
    pub mod3_source: IntParam,
    #[id = "mod3_amount"]
    pub mod3_amount: IntParam,
    #[id = "mod3_dest"]
    pub mod3_dest: IntParam,
    #[id = "mod4_source"]
    pub mod4_source: IntParam,
    #[id = "mod4_amount"]
    pub mod4_amount: IntParam,
    #[id = "mod4_dest"]
    pub mod4_dest: IntParam,
    #[id = "arp_active"]
    pub arp_active: IntParam,
    #[id = "arp_range"]
    pub arp_range: IntParam,
    #[id = "arp_clock"]
    pub arp_clock: IntParam,
    #[id = "arp_tempo"]
    pub arp_tempo: IntParam,
    #[id = "arp_mode"]
    pub arp_mode: IntParam,
    #[id = "cutoff"]
    pub cutoff: IntParam,
    #[id = "cutoff_keytrack"]
    pub cutoff_keytrack: IntParam,
    #[id = "cutoff_env1_sens"]
    pub cutoff_env1_sens: IntParam,
    #[id = "cutoff_velo_sens"]
    pub cutoff_velo_sens: IntParam,
    #[id = "cutoff_mod_source"]
    pub cutoff_mod_source: IntParam,
    #[id = "cutoff_mod_amount"]
    pub cutoff_mod_amount: IntParam,
    #[id = "resonance"]
    pub resonance: IntParam,
    #[id = "volume"]
    pub volume: IntParam,
    #[id = "volume_velo_sens"]
    pub volume_velo_sens: IntParam,
    #[id = "panning"]
    pub panning: IntParam,
    #[id = "ext_level"]
    pub ext_level: IntParam,
    #[id = "cv2_source"]
    pub cv2_source: IntParam,
    #[id = "cv2_amount"]
    pub cv2_amount: IntParam,

    #[persist = "editor_state"]
    pub editor_state: std::sync::Arc<nih_plug_egui::EguiState>,
    #[persist = "midi_out_port"]
    pub midi_out_port: parking_lot::RwLock<String>,
    #[persist = "midi_in_port"]
    pub midi_in_port: parking_lot::RwLock<String>,
    #[persist = "patch_name"]
    pub patch_name: parking_lot::RwLock<String>,
    #[persist = "library"]
    pub library: parking_lot::RwLock<crate::library::Library>,
    /// Device setup (Global / CV-Gate / Polyphony dumps) — Phase 5.
    #[persist = "device_setup"]
    pub device_setup: parking_lot::RwLock<crate::setup::DeviceSetup>,
}

impl Default for PulseParams {
    fn default() -> Self {
        Self {
            midi_channel: IntParam::new("MIDI Channel", 1, IntRange::Linear { min: 1, max: 16 }),
            device_id: IntParam::new("Device ID", 0, IntRange::Linear { min: 0, max: 126 }),
            host_midi_out: BoolParam::new("Host MIDI Out", true),
            osc1_semitone: make(&spec::PARAMS[0]),
            osc1_tune: make(&spec::PARAMS[1]),
            osc1_shape: make(&spec::PARAMS[2]),
            osc1_pw: make(&spec::PARAMS[3]),
            osc2_semitone: make(&spec::PARAMS[4]),
            osc2_tune: make(&spec::PARAMS[5]),
            osc2_shape: make(&spec::PARAMS[6]),
            osc2_pw: make(&spec::PARAMS[7]),
            osc2_keytrack: make(&spec::PARAMS[8]),
            osc2_sync: make(&spec::PARAMS[9]),
            osc3_semitone: make(&spec::PARAMS[10]),
            osc3_tune: make(&spec::PARAMS[11]),
            osc3_shape: make(&spec::PARAMS[12]),
            osc1_level: make(&spec::PARAMS[13]),
            osc2_level: make(&spec::PARAMS[14]),
            osc3_level: make(&spec::PARAMS[15]),
            noise_level: make(&spec::PARAMS[16]),
            lfo1_speed: make(&spec::PARAMS[17]),
            lfo1_shape: make(&spec::PARAMS[18]),
            lfo2_speed: make(&spec::PARAMS[19]),
            lfo2_delay: make(&spec::PARAMS[20]),
            env1_attack: make(&spec::PARAMS[21]),
            env1_decay: make(&spec::PARAMS[22]),
            env1_sustain: make(&spec::PARAMS[23]),
            env1_release: make(&spec::PARAMS[24]),
            env1_keytrack: make(&spec::PARAMS[25]),
            env1_trigger: make(&spec::PARAMS[26]),
            env2_attack: make(&spec::PARAMS[27]),
            env2_decay: make(&spec::PARAMS[28]),
            env2_sustain: make(&spec::PARAMS[29]),
            env2_release: make(&spec::PARAMS[30]),
            env2_keytrack: make(&spec::PARAMS[31]),
            env2_trigger: make(&spec::PARAMS[32]),
            pitch_mod_amount: make(&spec::PARAMS[33]),
            pitch_mod_source: make(&spec::PARAMS[34]),
            portamento_time: make(&spec::PARAMS[35]),
            portamento_mode: make(&spec::PARAMS[36]),
            pitchbend_scale: make(&spec::PARAMS[37]),
            mod1_source: make(&spec::PARAMS[38]),
            mod1_amount: make(&spec::PARAMS[39]),
            mod1_dest: make(&spec::PARAMS[40]),
            mod2_source: make(&spec::PARAMS[41]),
            mod2_amount: make(&spec::PARAMS[42]),
            mod2_dest: make(&spec::PARAMS[43]),
            mod3_source: make(&spec::PARAMS[44]),
            mod3_amount: make(&spec::PARAMS[45]),
            mod3_dest: make(&spec::PARAMS[46]),
            mod4_source: make(&spec::PARAMS[47]),
            mod4_amount: make(&spec::PARAMS[48]),
            mod4_dest: make(&spec::PARAMS[49]),
            arp_active: make(&spec::PARAMS[50]),
            arp_range: make(&spec::PARAMS[51]),
            arp_clock: make(&spec::PARAMS[52]),
            arp_tempo: make(&spec::PARAMS[53]),
            arp_mode: make(&spec::PARAMS[54]),
            cutoff: make(&spec::PARAMS[55]),
            cutoff_keytrack: make(&spec::PARAMS[56]),
            cutoff_env1_sens: make(&spec::PARAMS[57]),
            cutoff_velo_sens: make(&spec::PARAMS[58]),
            cutoff_mod_source: make(&spec::PARAMS[59]),
            cutoff_mod_amount: make(&spec::PARAMS[60]),
            resonance: make(&spec::PARAMS[61]),
            volume: make(&spec::PARAMS[62]),
            volume_velo_sens: make(&spec::PARAMS[63]),
            panning: make(&spec::PARAMS[64]),
            ext_level: make(&spec::PARAMS[65]),
            cv2_source: make(&spec::PARAMS[66]),
            cv2_amount: make(&spec::PARAMS[67]),
            editor_state: crate::gui::default_state(),
            midi_out_port: parking_lot::RwLock::new(String::new()),
            midi_in_port: parking_lot::RwLock::new(String::new()),
            patch_name: parking_lot::RwLock::new("Init".into()),
            library: parking_lot::RwLock::new(crate::library::Library::default()),
            device_setup: parking_lot::RwLock::new(crate::setup::DeviceSetup::default()),
        }
    }
}

impl PulseParams {
    /// Program parameter by spec index (0..68).
    pub fn program_param(&self, i: usize) -> &IntParam {
        match i {
            0 => &self.osc1_semitone,
            1 => &self.osc1_tune,
            2 => &self.osc1_shape,
            3 => &self.osc1_pw,
            4 => &self.osc2_semitone,
            5 => &self.osc2_tune,
            6 => &self.osc2_shape,
            7 => &self.osc2_pw,
            8 => &self.osc2_keytrack,
            9 => &self.osc2_sync,
            10 => &self.osc3_semitone,
            11 => &self.osc3_tune,
            12 => &self.osc3_shape,
            13 => &self.osc1_level,
            14 => &self.osc2_level,
            15 => &self.osc3_level,
            16 => &self.noise_level,
            17 => &self.lfo1_speed,
            18 => &self.lfo1_shape,
            19 => &self.lfo2_speed,
            20 => &self.lfo2_delay,
            21 => &self.env1_attack,
            22 => &self.env1_decay,
            23 => &self.env1_sustain,
            24 => &self.env1_release,
            25 => &self.env1_keytrack,
            26 => &self.env1_trigger,
            27 => &self.env2_attack,
            28 => &self.env2_decay,
            29 => &self.env2_sustain,
            30 => &self.env2_release,
            31 => &self.env2_keytrack,
            32 => &self.env2_trigger,
            33 => &self.pitch_mod_amount,
            34 => &self.pitch_mod_source,
            35 => &self.portamento_time,
            36 => &self.portamento_mode,
            37 => &self.pitchbend_scale,
            38 => &self.mod1_source,
            39 => &self.mod1_amount,
            40 => &self.mod1_dest,
            41 => &self.mod2_source,
            42 => &self.mod2_amount,
            43 => &self.mod2_dest,
            44 => &self.mod3_source,
            45 => &self.mod3_amount,
            46 => &self.mod3_dest,
            47 => &self.mod4_source,
            48 => &self.mod4_amount,
            49 => &self.mod4_dest,
            50 => &self.arp_active,
            51 => &self.arp_range,
            52 => &self.arp_clock,
            53 => &self.arp_tempo,
            54 => &self.arp_mode,
            55 => &self.cutoff,
            56 => &self.cutoff_keytrack,
            57 => &self.cutoff_env1_sens,
            58 => &self.cutoff_velo_sens,
            59 => &self.cutoff_mod_source,
            60 => &self.cutoff_mod_amount,
            61 => &self.resonance,
            62 => &self.volume,
            63 => &self.volume_velo_sens,
            64 => &self.panning,
            65 => &self.ext_level,
            66 => &self.cv2_source,
            67 => &self.cv2_amount,
            _ => unreachable!("param index {i}"),
        }
    }

    /// Snapshot raw values in dump-byte order.
    pub fn snapshot(&self) -> crate::sysex::ProgramData {
        let mut d = [0u8; spec::NUM_PARAMS];
        for (i, b) in d.iter_mut().enumerate() {
            *b = self.program_param(i).value().clamp(0, 127) as u8;
        }
        d
    }
}
