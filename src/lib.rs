//! Waldorf Pulse / Pulse+ editor & librarian — CLAP + VST3 via nih-plug.
//!
//! Audio passes through untouched (the plugin has no sound of its own).
//! Every program parameter is a host parameter; changes are sent to the
//! hardware as the CC listed in `spec::PARAMS`, either on the host's MIDI
//! output or directly to a MIDI port via `midir`. Incoming CCs / Program Dumps
//! from the Pulse update the parameters (bidirectional editing).

pub mod gui;
pub mod library;
pub mod setup;
pub mod midi_io;
pub mod params;
pub mod spec;
pub mod sysex;

use midi_io::MidiIo;
use nih_plug::prelude::*;
use params::PulseParams;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;

/// Something the hardware told us that the GUI must handle.
#[derive(Clone, Debug)]
pub enum HwMsg {
    /// Program dump: (program number, is_bulk, data).
    Program(u8, bool, sysex::ProgramData),
    Global(sysex::GlobalParams),
    CvGate(sysex::CvGateParams),
    Polyphony { count_minus_one: u8, id_minus_one: u8 },
}

pub struct PulseEditor {
    params: Arc<PulseParams>,
    midi: Arc<MidiIo>,
    /// Last raw value sent per parameter; -1 = never.
    last_sent: [i32; spec::NUM_PARAMS],
    /// Set on load/activate so the whole patch is pushed to the edit buffer ("total recall").
    recall_pending: Arc<AtomicBool>,
    /// Latest raw values received *from* the hardware (CC or Program Dump),
    /// -1 = nothing received. nih-plug only lets the GUI thread write host
    /// parameters, so the editor (Phase 4) drains this into the params via
    /// `GuiContext`; until then it is the bidirectional mirror.
    pub hw_values: Arc<[AtomicI32; spec::NUM_PARAMS]>,
    pub hw_dirty: Arc<AtomicBool>,
    /// Program dumps received from the hardware, for the librarian (GUI drains).
    dump_tx: crossbeam_channel::Sender<HwMsg>,
    dump_rx: crossbeam_channel::Receiver<HwMsg>,
    /// Incremented on every MIDI message in or out; drives the MIDI LED.
    pub midi_activity: Arc<AtomicU32>,
}

impl Default for PulseEditor {
    fn default() -> Self {
        let (tx, rx) = crossbeam_channel::bounded(128);
        Self {
            params: Arc::new(PulseParams::default()),
            midi: Arc::new(MidiIo::default()),
            last_sent: [-1; spec::NUM_PARAMS],
            recall_pending: Arc::new(AtomicBool::new(true)),
            hw_values: Arc::new(std::array::from_fn(|_| AtomicI32::new(-1))),
            hw_dirty: Arc::new(AtomicBool::new(false)),
            dump_tx: tx,
            dump_rx: rx,
            midi_activity: Arc::new(AtomicU32::new(0)),
        }
    }
}

impl PulseEditor {
    fn channel0(&self) -> u8 {
        (self.params.midi_channel.value() - 1).clamp(0, 15) as u8
    }

    fn open_persisted_ports(&self) {
        let out = self.params.midi_out_port.read().clone();
        if !out.is_empty() && self.midi.out_name.lock().as_deref() != Some(&out) {
            let _ = self.midi.open_output(&out);
        }
        let inp = self.params.midi_in_port.read().clone();
        if !inp.is_empty() && self.midi.in_name.lock().as_deref() != Some(&inp) {
            let _ = self.midi.open_input(&inp);
        }
    }

    /// Record a raw value coming *from* the hardware.
    fn apply_incoming(&mut self, idx: usize, raw: u8) {
        let (lo, hi) = spec::PARAMS[idx].raw_range();
        let raw = raw.clamp(lo, hi) as i32;
        if self.hw_values[idx].swap(raw, Ordering::Relaxed) != raw {
            self.hw_dirty.store(true, Ordering::Relaxed);
        }
    }
}

impl Plugin for PulseEditor {
    const NAME: &'static str = "Pulse Editor";
    const VENDOR: &'static str = "Justin Kase";
    const URL: &'static str = "https://github.com/Justin-Kase/pulse-editor";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Stereo passthrough so the plugin can sit on the Pulse's audio return track.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout { main_input_channels: None, main_output_channels: None, ..AudioIOLayout::const_default() },
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let shared = Arc::new(gui::Shared {
            midi: self.midi.clone(),
            hw_values: self.hw_values.clone(),
            hw_dirty: self.hw_dirty.clone(),
            recall_pending: self.recall_pending.clone(),
            dumps: self.dump_rx.clone(),
            midi_activity: self.midi_activity.clone(),
        });
        gui::create(self.params.clone(), shared)
    }

    fn initialize(&mut self, _layout: &AudioIOLayout, _cfg: &BufferConfig, _ctx: &mut impl InitContext<Self>) -> bool {
        self.open_persisted_ports();
        self.recall_pending.store(true, Ordering::Relaxed);
        true
    }

    fn reset(&mut self) {
        self.last_sent = [-1; spec::NUM_PARAMS];
    }

    fn process(&mut self, _buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, ctx: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let ch = self.channel0();
        let host_out = self.params.host_midi_out.value();

        // 1. Incoming MIDI from the host (CC echo from the Pulse if the user routed it here).
        while let Some(ev) = ctx.next_event() {
            if let NoteEvent::MidiCC { cc, value, .. } = ev {
                if let Some(p) = spec::by_cc(cc) {
                    let raw = (value * 127.0).round() as u8;
                    self.apply_incoming(p.index(), raw);
                }
            }
        }

        // 2. Incoming MIDI from the direct port.
        let incoming: Vec<Vec<u8>> = self.midi.poll().collect();
        if !incoming.is_empty() {
            self.midi_activity.fetch_add(incoming.len() as u32, Ordering::Relaxed);
        }
        for msg in incoming {
            match msg.first() {
                Some(&s) if s & 0xF0 == 0xB0 && msg.len() >= 3 => {
                    if let Some(p) = spec::by_cc(msg[1]) {
                        self.apply_incoming(p.index(), msg[2]);
                    }
                }
                Some(&0xF0) => {
                    let dev = self.params.device_id.value() as u8;
                    match sysex::parse(&msg, Some(dev)) {
                        Ok(sysex::Incoming::Program { program, data }) => {
                            // Edit-buffer dump: mirror into the editor and offer it to the librarian.
                            for (i, &raw) in data.iter().enumerate() {
                                self.apply_incoming(i, raw);
                            }
                            let _ = self.dump_tx.try_send(HwMsg::Program(program, false, data));
                        }
                        Ok(sysex::Incoming::ProgramBulk { program, data }) => {
                            let _ = self.dump_tx.try_send(HwMsg::Program(program, true, data));
                        }
                        Ok(sysex::Incoming::Global(g)) => { let _ = self.dump_tx.try_send(HwMsg::Global(g)); }
                        Ok(sysex::Incoming::CvGate(c)) => { let _ = self.dump_tx.try_send(HwMsg::CvGate(c)); }
                        Ok(sysex::Incoming::Polyphony { count_minus_one, id_minus_one }) => {
                            let _ = self.dump_tx.try_send(HwMsg::Polyphony { count_minus_one, id_minus_one });
                        }
                        Err(_) => {}
                    }
                }
                _ => {}
            }
        }

        // 3. Total recall: push the entire patch to the edit buffer once after load.
        if self.recall_pending.swap(false, Ordering::Relaxed) {
            let dev = self.params.device_id.value() as u8;
            let data = self.params.snapshot();
            self.midi.send(&sysex::program_dump(dev, 0, &data));
            self.midi_activity.fetch_add(1, Ordering::Relaxed);
            for (i, &raw) in data.iter().enumerate() {
                self.last_sent[i] = raw as i32;
                if host_out {
                    ctx.send_event(NoteEvent::MidiCC { timing: 0, channel: ch, cc: spec::PARAMS[i].cc, value: raw as f32 / 127.0 });
                }
            }
        }

        // 4. Outgoing: any parameter that changed since the last block becomes a CC.
        //    A change that merely matches what the hardware just told us is not echoed.
        for i in 0..spec::NUM_PARAMS {
            let v = self.params.program_param(i).value();
            if v != self.last_sent[i] {
                self.last_sent[i] = v;
                if self.hw_values[i].load(Ordering::Relaxed) == v {
                    continue;
                }
                let cc = spec::PARAMS[i].cc;
                self.midi.send_cc(ch, cc, v as u8);
                self.midi_activity.fetch_add(1, Ordering::Relaxed);
                if host_out {
                    ctx.send_event(NoteEvent::MidiCC { timing: 0, channel: ch, cc, value: v as f32 / 127.0 });
                }
            }
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for PulseEditor {
    const CLAP_ID: &'static str = "com.justinkase.pulse-editor";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Waldorf Pulse / Pulse+ editor & librarian");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::NoteEffect, ClapFeature::Utility];
}

impl Vst3Plugin for PulseEditor {
    const VST3_CLASS_ID: [u8; 16] = *b"JKPulseEditor001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Tools, Vst3SubCategory::Instrument];
}

nih_export_clap!(PulseEditor);
nih_export_vst3!(PulseEditor);
