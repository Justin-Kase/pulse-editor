//! Skeuomorphic editor modelled on the Waldorf Pulse / Pulse+ front panel.
//!
//! Left: the orange "oval" with the MOD SOURCES and DESTINATIONS tables around
//! the red LED display, the ▼/▲ scroll keys (Compare / Store), the Mode key
//! (Dump) and the Shift key.  Right: the parameter matrix — one row per
//! parameter level, six columns, each cell carrying a main (white) and shift
//! (orange) parameter — with the six rotary pots underneath.  Every cell is
//! directly editable (drag / scroll / double-click; enums open a menu); the pots
//! edit the row whose LED is lit, exactly as on the hardware.
//!
//! The GUI is also where hardware → plugin sync completes: values the audio
//! thread received from the Pulse (`hw_values`) are written into the host
//! parameters here, because nih-plug only allows parameter writes via
//! `ParamSetter` on the GUI thread.

use crate::library::{Slot as LibSlot, SLOTS};
use crate::midi_io::{self, MidiIo};
use crate::params::PulseParams;
use crate::spec::{self, Kind, ParamSpec, MOD_DESTS, MOD_SOURCES};
use crate::setup::{self, DeviceSetup};
use crate::sysex;
use crate::HwMsg;
use nih_plug::prelude::*;
use nih_plug_egui::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use nih_plug_egui::{create_egui_editor, EguiState};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;

pub const WIDTH: u32 = 1480;
pub const HEIGHT: u32 = 600;

// Panel palette (sampled from the hardware: dark blue-grey Nextel paint,
// white silkscreen, orange shift legends, red Pulse+ LEDs).
const BEZEL: Color32 = Color32::from_rgb(0xb9, 0xbb, 0xbf);
const PANEL: Color32 = Color32::from_rgb(0x2a, 0x2e, 0x37);
const PANEL_DARK: Color32 = Color32::from_rgb(0x1f, 0x22, 0x29);
const SILK: Color32 = Color32::from_rgb(0xe6, 0xe7, 0xea);
const SILK_DIM: Color32 = Color32::from_rgb(0xa8, 0xab, 0xb3);
const ORANGE: Color32 = Color32::from_rgb(0xf0, 0x8c, 0x1e);
const ORANGE_DIM: Color32 = Color32::from_rgb(0xb8, 0x68, 0x14);
const LED_RED: Color32 = Color32::from_rgb(0xff, 0x2a, 0x1e);
const LED_OFF: Color32 = Color32::from_rgb(0x4a, 0x1a, 0x18);
const DISPLAY_BG: Color32 = Color32::from_rgb(0x12, 0x08, 0x08);
const KNOB_CAP: Color32 = Color32::from_rgb(0x9c, 0x9e, 0xa5);
const KNOB_CAP_DARK: Color32 = Color32::from_rgb(0x6c, 0x6e, 0x75);
const KEY_GREY: Color32 = Color32::from_rgb(0x7d, 0x80, 0x88);
const KEY_BLUE: Color32 = Color32::from_rgb(0x2f, 0x9f, 0xd8);
const VALUE_BG: Color32 = Color32::from_rgb(0x1a, 0x1d, 0x24);

/// Shared with the audio thread.
pub struct Shared {
    pub midi: Arc<MidiIo>,
    pub hw_values: Arc<[AtomicI32; spec::NUM_PARAMS]>,
    pub hw_dirty: Arc<AtomicBool>,
    pub recall_pending: Arc<AtomicBool>,
    pub dumps: crossbeam_channel::Receiver<crate::HwMsg>,
    pub midi_activity: Arc<AtomicU32>,
}

struct GuiState {
    inputs: Vec<String>,
    outputs: Vec<String>,
    last_scan: f64,
    status: String,
    /// Row whose LED is lit; the pots edit this row.
    row: usize,
    /// Shift key latched: pots edit the orange parameters.
    shift: bool,
    /// Selected modulation slot (MOD row "Select"), 0..4.
    mod_slot: usize,
    /// Text on the LED display and when it was last changed.
    display: String,
    display_at: f64,
    /// Open enum menu: (unique id, anchor rect).
    popup: Option<(Id, Rect)>,
    /// Librarian window.
    library_open: bool,
    setup_open: bool,
    /// Pending slot requests / sends, paced so the Pulse is not flooded.
    queue: std::collections::VecDeque<Job>,
    next_job_at: f64,
    /// MIDI LED: last activity counter seen and when it changed.
    last_activity: u32,
    activity_at: f64,
    /// Which slot the next incoming edit-buffer dump should be stored into (after "Get").
    capture_slot: Option<usize>,
    files: Vec<std::path::PathBuf>,
    files_scanned: f64,
    /// Section locks, one per matrix row: locked rows are untouched by Load / Init / Random.
    locks: [bool; ROWS.len()],
    /// Reference program for Compare (last loaded / received / initialised patch).
    reference: Option<sysex::ProgramData>,
    /// While comparing: the edited program to restore when Compare is released.
    compare_backup: Option<sysex::ProgramData>,
    rng: u64,
}

#[derive(Clone, Copy)]
enum Job {
    Request(usize),
    Send(usize),
}

impl Default for GuiState {
    fn default() -> Self {
        Self {
            inputs: vec![],
            outputs: vec![],
            last_scan: -10.0,
            status: String::new(),
            row: 0,
            shift: false,
            mod_slot: 0,
            display: "P.01".into(),
            display_at: 0.0,
            popup: None,
            library_open: std::env::var_os("PULSE_EDITOR_SHOW_LIBRARY").is_some(), // debug/screenshot aid
            setup_open: std::env::var_os("PULSE_EDITOR_SHOW_SETUP").is_some(),
            queue: Default::default(),
            next_job_at: 0.0,
            last_activity: 0,
            activity_at: -10.0,
            capture_slot: None,
            files: vec![],
            files_scanned: -100.0,
            locks: [false; ROWS.len()],
            reference: None,
            compare_backup: None,
            rng: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

pub fn default_state() -> Arc<EguiState> {
    EguiState::from_size(WIDTH, HEIGHT)
}

pub fn create(params: Arc<PulseParams>, shared: Arc<Shared>) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    create_egui_editor(
        egui_state,
        GuiState::default(),
        |_, _| {},
        move |ctx, setter, state| {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            sync_from_hardware(&params, &shared, setter, state, ctx.input(|i| i.time));
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BEZEL)).show(ctx, |ui| {
                draw(ui, &params, &shared, setter, state);
            });
        },
    )
}

/// Push values received from the Pulse into the host parameters.
fn sync_from_hardware(params: &PulseParams, shared: &Shared, setter: &ParamSetter, state: &mut GuiState, now: f64) {
    if !shared.hw_dirty.swap(false, Ordering::Relaxed) {
        return;
    }
    for i in 0..spec::NUM_PARAMS {
        let v = shared.hw_values[i].load(Ordering::Relaxed);
        if v < 0 {
            continue;
        }
        let p = params.program_param(i);
        if p.value() != v {
            setter.begin_set_parameter(p);
            setter.set_parameter(p, v);
            setter.end_set_parameter(p);
            show_value(state, &spec::PARAMS[i], v, now);
        }
    }
}

// ---------------------------------------------------------------------------
// What a matrix cell controls
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Slot {
    /// A program parameter, by spec id.
    P(&'static str),
    /// Global: MIDI channel / device id (plugin params, not program data).
    Chan,
    DevId,
    /// MOD row: slot select (GUI-local), and the selected slot's fields.
    ModSel,
    ModSrc,
    ModAmt,
    ModDst,
    None,
}

struct Cell {
    main: (Slot, &'static str),
    shift: (Slot, &'static str),
}

const fn c(ms: Slot, ml: &'static str, ss: Slot, sl: &'static str) -> Cell {
    Cell { main: (ms, ml), shift: (ss, sl) }
}
const fn m(ms: Slot, ml: &'static str) -> Cell {
    Cell { main: (ms, ml), shift: (Slot::None, "") }
}
const EMPTY: Cell = Cell { main: (Slot::None, ""), shift: (Slot::None, "") };

struct Row {
    name: &'static str,
    orange: bool,
    cells: [Cell; 6],
}

use Slot::P;
/// The parameter matrix as printed on the panel (manual, Diagram 3), top to bottom.
const ROWS: [Row; 11] = [
    Row { name: "OSC1", orange: false, cells: [
        c(P("osc1_semitone"), "Semitone", P("osc1_tune"), "Tune"),
        c(P("osc1_shape"), "Shape", P("osc1_pw"), "PW"),
        EMPTY,
        m(P("pitchbend_scale"), "Pitchbend Scale"),
        c(P("pitch_mod_amount"), "Pitch Mod", P("pitch_mod_source"), "Source"),
        c(P("portamento_time"), "Portamento", P("portamento_mode"), "Mode"),
    ]},
    Row { name: "OSC2", orange: false, cells: [
        c(P("osc2_semitone"), "Semitone", P("osc2_tune"), "Tune"),
        c(P("osc2_shape"), "Shape", P("osc2_pw"), "PW"),
        c(P("osc2_sync"), "Sync", P("osc2_keytrack"), "Keytrack"),
        EMPTY, EMPTY, EMPTY,
    ]},
    Row { name: "OSC3", orange: false, cells: [
        c(P("osc3_semitone"), "Semitone", P("osc3_tune"), "Tune"),
        m(P("osc3_shape"), "Shape"),
        EMPTY, EMPTY, EMPTY, EMPTY,
    ]},
    Row { name: "MIX", orange: false, cells: [
        m(P("osc1_level"), "Osc 1"),
        c(P("osc2_level"), "Osc 2", P("ext_level"), "External"),
        c(P("osc3_level"), "Osc 3", P("noise_level"), "Noise"),
        c(P("lfo1_speed"), "LFO1 Speed", P("lfo1_shape"), "Shape"),
        c(P("lfo2_speed"), "LFO2 Speed", P("lfo2_delay"), "Delay"),
        EMPTY,
    ]},
    Row { name: "ENV1", orange: false, cells: [
        m(P("env1_attack"), "Attack"), m(P("env1_decay"), "Decay"), m(P("env1_sustain"), "Sustain"),
        m(P("env1_release"), "Release"), m(P("env1_keytrack"), "Keytrack"), m(P("env1_trigger"), "Trigger"),
    ]},
    Row { name: "ENV2", orange: false, cells: [
        m(P("env2_attack"), "Attack"), m(P("env2_decay"), "Decay"), m(P("env2_sustain"), "Sustain"),
        m(P("env2_release"), "Release"), m(P("env2_keytrack"), "Keytrack"), m(P("env2_trigger"), "Trigger"),
    ]},
    Row { name: "MOD", orange: false, cells: [
        m(Slot::ModSel, "Select"), m(Slot::ModSrc, "Source"), m(Slot::ModAmt, "Amount"), m(Slot::ModDst, "Destination"),
        EMPTY, EMPTY,
    ]},
    Row { name: "GLB", orange: true, cells: [
        c(Slot::Chan, "MIDI Channel", Slot::DevId, "ID"),
        c(P("cv2_source"), "CV2 Source", P("cv2_amount"), "Amount"),
        EMPTY, EMPTY, EMPTY, EMPTY,
    ]},
    Row { name: "VCA", orange: false, cells: [
        c(P("volume"), "Volume", P("volume_velo_sens"), "Velo Sens"),
        m(P("panning"), "Panning"),
        EMPTY, EMPTY, EMPTY, EMPTY,
    ]},
    Row { name: "ARP", orange: false, cells: [
        c(P("arp_active"), "Active", P("arp_range"), "Range"),
        c(P("arp_tempo"), "Tempo", P("arp_clock"), "Clock"),
        m(P("arp_mode"), "Mode"),
        EMPTY, EMPTY, EMPTY,
    ]},
    Row { name: "VCF", orange: false, cells: [
        c(P("cutoff"), "Cutoff", P("cutoff_keytrack"), "Keytrack"),
        c(P("cutoff_env1_sens"), "Env1 Sens", P("cutoff_velo_sens"), "Velo Sens"),
        c(P("cutoff_mod_amount"), "Cutoff Mod", P("cutoff_mod_source"), "Source"),
        m(P("resonance"), "Resonance"),
        EMPTY, EMPTY,
    ]},
];

fn spec_index(id: &str) -> usize {
    spec::PARAMS.iter().position(|p| p.id == id).unwrap_or_else(|| panic!("unknown param id {id}"))
}

/// Resolve a slot to a concrete host parameter (+ its spec, if a program param).
fn resolve<'a>(slot: Slot, params: &'a PulseParams, state: &GuiState) -> Option<(&'a IntParam, Option<&'static ParamSpec>)> {
    let prog = |id: &str| {
        let i = spec_index(id);
        Some((params.program_param(i), Some(&spec::PARAMS[i])))
    };
    match slot {
        Slot::P(id) => prog(id),
        Slot::Chan => Some((&params.midi_channel, None)),
        Slot::DevId => Some((&params.device_id, None)),
        Slot::ModSrc => prog(&format!("mod{}_source", state.mod_slot + 1)),
        Slot::ModAmt => prog(&format!("mod{}_amount", state.mod_slot + 1)),
        Slot::ModDst => prog(&format!("mod{}_dest", state.mod_slot + 1)),
        Slot::ModSel | Slot::None => None,
    }
}

fn is_enum(sp: Option<&ParamSpec>) -> bool {
    matches!(sp.map(|s| s.kind), Some(Kind::Enum | Kind::ModSource | Kind::ModDest))
}

fn value_text(p: &IntParam, sp: Option<&ParamSpec>) -> String {
    match sp {
        Some(s) => s.display(p.value().clamp(0, 127) as u8),
        None => p.value().to_string(),
    }
}

fn show_value(state: &mut GuiState, sp: &ParamSpec, v: i32, now: f64) {
    let txt = match sp.kind {
        Kind::Enum | Kind::ModSource | Kind::ModDest => format!("{:>3}", v - sp.raw_range().0 as i32),
        _ => sp.display(v.clamp(0, 127) as u8),
    };
    state.display = txt;
    state.display_at = now;
}

fn set(p: &IntParam, setter: &ParamSetter, v: i32) {
    setter.begin_set_parameter(p);
    setter.set_parameter(p, v);
    setter.end_set_parameter(p);
}

fn range_of(p: &IntParam) -> (i32, i32) {
    match p.range() {
        IntRange::Linear { min, max } => (min, max),
        _ => (0, 127),
    }
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

const PANEL_RECT: Rect = Rect { min: Pos2::new(8.0, 8.0), max: Pos2::new(WIDTH as f32 - 8.0, 530.0) };
const OVAL_RECT: Rect = Rect { min: Pos2::new(56.0, 16.0), max: Pos2::new(592.0, 292.0) };
const DISPLAY_RECT: Rect = Rect { min: Pos2::new(255.0, 100.0), max: Pos2::new(375.0, 162.0) };
const MATRIX_X: f32 = 650.0;
const MATRIX_Y: f32 = 22.0;
const COL_W: f32 = 118.0;
const ROW_H: f32 = 34.0;
const LED_X: f32 = 632.0;
const NAME_W: f32 = 46.0;
const POT_Y: f32 = 462.0;
const POT_R: f32 = 30.0;

fn cell_rect(row: usize, col: usize) -> Rect {
    Rect::from_min_size(
        Pos2::new(MATRIX_X + col as f32 * COL_W, MATRIX_Y + row as f32 * ROW_H),
        Vec2::new(COL_W, ROW_H),
    )
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

fn draw(ui: &mut Ui, params: &PulseParams, shared: &Shared, setter: &ParamSetter, state: &mut GuiState) {
    let now = ui.input(|i| i.time);
    panel_background(ui);
    oval_section(ui, params, state);
    if keys_section(ui, shared, state, now) {
        toggle_compare(params, setter, state, now);
    }
    logos(ui);
    matrix(ui, params, setter, state, now);
    pots(ui, params, setter, state, now);
    utility_strip(ui, params, shared, setter, state, now);
    popup_menu(ui, params, setter, state, now);
    intake_dumps(params, shared, state);
    run_jobs(params, shared, state, now);
    librarian(ui, params, shared, setter, state, now);
    setup_window(ui, params, shared, state);
}

/// Store program dumps that arrived from the hardware into the library.
fn intake_dumps(params: &PulseParams, shared: &Shared, state: &mut GuiState) {
    while let Ok(msg) = shared.dumps.try_recv() {
        match msg {
            HwMsg::Program(program, bulk, data) => {
                let mut lib = params.library.write();
                if bulk {
                    lib.store_from_hardware(program, &data);
                    state.status = format!("received P.{:02}", program + 1);
                } else if let Some(slot) = state.capture_slot.take() {
                    lib.store_from_hardware(slot as u8, &data);
                    state.status = format!("received edit buffer → P.{:02}", slot + 1);
                } else {
                    state.status = "received edit buffer".into();
                }
                if !bulk {
                    state.reference = Some(data);
                }
            }
            HwMsg::Global(g) => {
                let mut d = params.device_setup.write();
                d.global = g;
                d.global_known = true;
                state.status = "received global dump".into();
            }
            HwMsg::CvGate(c) => {
                let mut d = params.device_setup.write();
                d.cvgate = c;
                d.cvgate_known = true;
                state.status = "received CV/Gate dump".into();
            }
            HwMsg::Polyphony { count_minus_one, id_minus_one } => {
                let mut d = params.device_setup.write();
                d.stack_count = count_minus_one + 1;
                d.stack_position = id_minus_one + 1;
                d.poly_known = true;
                state.status = "received polyphony dump".into();
            }
        }
    }
}

/// One paced hardware transaction per 120 ms.
fn run_jobs(params: &PulseParams, shared: &Shared, state: &mut GuiState, now: f64) {
    if now < state.next_job_at {
        return;
    }
    let Some(job) = state.queue.pop_front() else { return };
    state.next_job_at = now + 0.12;
    let dev = params.device_id.value() as u8;
    match job {
        Job::Request(i) => {
            shared.midi.send(&sysex::program_bulk_dump_request(dev, i as u8));
        }
        Job::Send(i) => {
            if let Some(slot) = params.library.read().slot(i) {
                shared.midi.send(&sysex::program_bulk_dump(dev, i as u8, &slot.program()));
            }
        }
    }
    shared.midi_activity.fetch_add(1, Ordering::Relaxed);
    if state.queue.is_empty() {
        state.status = "transfer done".into();
    } else {
        state.status = format!("{} transfers pending", state.queue.len());
    }
}

fn load_slot_into_editor(params: &PulseParams, setter: &ParamSetter, state: &mut GuiState, slot: &LibSlot) {
    let data = slot.program();
    apply_program(params, setter, state, &data, true);
    *params.patch_name.write() = slot.name.clone();
    state.reference = Some(data);
}

/// Write a program into the editor params; with `respect_locks`, locked rows keep their values.
fn apply_program(params: &PulseParams, setter: &ParamSetter, state: &GuiState, data: &sysex::ProgramData, respect_locks: bool) {
    let locked = if respect_locks { locked_params(state) } else { [false; spec::NUM_PARAMS] };
    for (i, &raw) in data.iter().enumerate() {
        if !locked[i] {
            set(params.program_param(i), setter, raw as i32);
        }
    }
}

/// Which program parameters belong to a locked row.
fn locked_params(state: &GuiState) -> [bool; spec::NUM_PARAMS] {
    let mut out = [false; spec::NUM_PARAMS];
    for (ri, row) in ROWS.iter().enumerate() {
        if !state.locks[ri] {
            continue;
        }
        for cell in &row.cells {
            for (slot, _) in [cell.main, cell.shift] {
                match slot {
                    Slot::P(id) => out[spec_index(id)] = true,
                    Slot::ModSrc | Slot::ModAmt | Slot::ModDst | Slot::ModSel => {
                        for (i, sp) in spec::PARAMS.iter().enumerate() {
                            if sp.id.starts_with("mod") && sp.id.as_bytes()[3].is_ascii_digit() {
                                out[i] = true;
                            }
                        }
                    }
                    Slot::Chan | Slot::DevId | Slot::None => {}
                }
            }
        }
    }
    out
}

fn next_rand(state: &mut GuiState) -> u64 {
    // xorshift64*
    let mut x = state.rng;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    state.rng = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// Randomise every unlocked program parameter within its legal range.
fn randomize(params: &PulseParams, setter: &ParamSetter, state: &mut GuiState, now: f64) {
    state.rng ^= (now * 1e6) as u64 | 1;
    let locked = locked_params(state);
    for i in 0..spec::NUM_PARAMS {
        if locked[i] {
            continue;
        }
        let (lo, hi) = spec::PARAMS[i].raw_range();
        let span = (hi - lo) as u64 + 1;
        let v = lo as u64 + next_rand(state) % span;
        set(params.program_param(i), setter, v as i32);
    }
    state.display = "rnd".into();
    state.display_at = now;
}

/// Toggle Compare: swap the edit buffer with the reference program (hardware: Shift + ▲).
fn toggle_compare(params: &PulseParams, setter: &ParamSetter, state: &mut GuiState, now: f64) {
    if let Some(backup) = state.compare_backup.take() {
        apply_program(params, setter, state, &backup, false);
        state.display = "Edit".into();
    } else if let Some(reference) = state.reference {
        state.compare_backup = Some(params.snapshot());
        apply_program(params, setter, state, &reference, false);
        state.display = "CmP".into();
    } else {
        state.status = "nothing to compare with (load or receive a patch first)".into();
        return;
    }
    state.display_at = now;
}

fn librarian(ui: &mut Ui, params: &PulseParams, shared: &Shared, setter: &ParamSetter, state: &mut GuiState, now: f64) {
    if !state.library_open {
        return;
    }
    if now - state.files_scanned > 3.0 {
        state.files = params.library.read().syx_files();
        state.files_scanned = now;
    }
    let dev = params.device_id.value() as u8;
    let mut open = true;
    egui::Window::new("Librarian — user memory P.1 … P.40")
        .open(&mut open)
        .collapsible(false)
        .fixed_pos(Pos2::new(20.0, 14.0))
        .fixed_size(Vec2::new(1400.0, 520.0))
        .resizable(false)
        .frame(egui::Frame::window(ui.style()).fill(PANEL_DARK).stroke(Stroke::new(1.5_f32, ORANGE)))
        .show(ui.ctx(), |ui| {
            ui.visuals_mut().override_text_color = Some(SILK);
            ui.horizontal(|ui| {
                if ui.button("Request bank").on_hover_text("Bulk dump request for all 40 slots").clicked() {
                    state.queue.extend((0..SLOTS).map(Job::Request));
                }
                if ui.button("Send bank").on_hover_text("Write every filled slot into the Pulse's user memory").clicked() {
                    let lib = params.library.read();
                    state.queue.extend((0..SLOTS).filter(|&i| lib.slot(i).is_some()).map(Job::Send));
                }
                ui.separator();
                ui.label("Folder");
                let mut folder = params.library.read().folder.clone();
                if ui.add(egui::TextEdit::singleline(&mut folder).desired_width(320.0)).changed() {
                    params.library.write().folder = folder;
                    state.files_scanned = -100.0;
                }
                if ui.button("Export bank .syx").clicked() {
                    let name = format!("Pulse bank {}", chrono_stamp());
                    match params.library.read().export_bank(dev, &name) {
                        Ok(p) => state.status = format!("wrote {}", p.display()),
                        Err(e) => state.status = format!("export failed: {e}"),
                    }
                    state.files_scanned = -100.0;
                }
                if ui.button("Export edit buffer .syx").clicked() {
                    let name = params.patch_name.read().clone();
                    match params.library.read().export_patch(dev, &name, &params.snapshot()) {
                        Ok(p) => state.status = format!("wrote {}", p.display()),
                        Err(e) => state.status = format!("export failed: {e}"),
                    }
                    state.files_scanned = -100.0;
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                egui::Grid::new("slots").num_columns(4).spacing(Vec2::new(6.0, 4.0)).show(ui, |ui| {
                    for i in 0..SLOTS {
                        slot_cell(ui, params, setter, state, i);
                        if i % 4 == 3 {
                            ui.end_row();
                        }
                    }
                });
            });
            ui.separator();
            ui.colored_label(SILK_DIM, ".syx files in folder — click to import into the slots above");
            egui::ScrollArea::vertical().max_height(90.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if state.files.is_empty() {
                        ui.colored_label(SILK_DIM, "— none —");
                    }
                    let files = state.files.clone();
                    for p in files {
                        let label = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        if ui.selectable_label(false, &label).clicked() {
                            match std::fs::read(&p) {
                                Ok(bytes) => {
                                    let stem = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                                    let n = params.library.write().import_syx(&bytes, &stem);
                                    let foreign = crate::library::Library::foreign_waldorf_messages(&bytes);
                                    state.status = if n == 0 && foreign > 0 {
                                        format!("{label}: {foreign} Waldorf message(s) from another model (Pulse 2?) — not a Pulse/Pulse+ dump, cannot convert")
                                    } else {
                                        format!("imported {n} program(s) from {label}")
                                    };
                                }
                                Err(e) => state.status = format!("{label}: {e}"),
                            }
                        }
                    }
                });
            });
            ui.colored_label(SILK_DIM, &state.status);
        });
    let _ = shared;
    state.library_open = open;
}

fn chrono_stamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("{secs}")
}

fn slot_cell(ui: &mut Ui, params: &PulseParams, setter: &ParamSetter, state: &mut GuiState, i: usize) {
    let existing = params.library.read().slot(i).cloned();
    egui::Frame::new()
        .fill(VALUE_BG)
        .stroke(Stroke::new(1.0_f32, if existing.is_some() { SILK_DIM } else { Color32::from_white_alpha(14) }))
        .inner_margin(4.0)
        .corner_radius(3.0)
        .show(ui, |ui| {
            ui.set_width(330.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.colored_label(ORANGE, format!("P.{:02}", i + 1));
                let mut name = existing.as_ref().map(|s| s.name.clone()).unwrap_or_default();
                let resp = ui.add_enabled(existing.is_some(), egui::TextEdit::singleline(&mut name).desired_width(96.0).hint_text("empty"));
                if resp.changed() {
                    if let Some(Some(s)) = params.library.write().slots.get_mut(i) {
                        s.name = name;
                    }
                }
                if ui.add_enabled(existing.is_some(), egui::Button::new("Load").small()).on_hover_text("Slot → editor (and edit buffer)").clicked() {
                    if let Some(s) = &existing {
                        load_slot_into_editor(params, setter, state, s);
                        state.status = format!("loaded P.{:02}", i + 1);
                    }
                }
                if ui.add(egui::Button::new("Save").small()).on_hover_text("Editor → slot").clicked() {
                    let name = params.patch_name.read().clone();
                    params.library.write().set(i, Some(LibSlot::new(name, &params.snapshot())));
                }
                if ui.add(egui::Button::new("Get").small()).on_hover_text("Bulk dump request for this slot").clicked() {
                    state.queue.push_back(Job::Request(i));
                }
                if ui.add_enabled(existing.is_some(), egui::Button::new("Send").small()).on_hover_text("Write slot into the Pulse's user memory").clicked() {
                    state.queue.push_back(Job::Send(i));
                }
                if ui.add_enabled(existing.is_some(), egui::Button::new("✕").small()).on_hover_text("Clear slot (plugin only)").clicked() {
                    params.library.write().set(i, None);
                }
            });
        });
}

fn panel_background(ui: &mut Ui) {
    let p = ui.painter();
    // rack-ear screws
    for &(x, y) in &[(20.0, 20.0), (20.0, 518.0), (WIDTH as f32 - 20.0, 20.0), (WIDTH as f32 - 20.0, 518.0)] {
        p.circle_filled(Pos2::new(x, y), 5.0, Color32::from_rgb(0x8a, 0x8c, 0x90));
        p.circle_stroke(Pos2::new(x, y), 5.0, Stroke::new(1.0_f32, Color32::from_rgb(0x60, 0x62, 0x66)));
        p.line_segment([Pos2::new(x - 3.0, y), Pos2::new(x + 3.0, y)], Stroke::new(1.0_f32, Color32::from_rgb(0x50, 0x52, 0x56)));
    }
    let inner = PANEL_RECT.shrink2(Vec2::new(24.0, 0.0));
    p.rect_filled(inner, CornerRadius::same(3), PANEL);
    // very subtle Nextel speckle
    let mut seed: u32 = 0x9e37_79b9;
    for _ in 0..1400 {
        seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5;
        let x = inner.min.x + (seed % 10_000) as f32 / 10_000.0 * inner.width();
        seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5;
        let y = inner.min.y + (seed % 10_000) as f32 / 10_000.0 * inner.height();
        p.circle_filled(Pos2::new(x, y), 0.7, Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 14));
    }
    p.rect_stroke(inner, CornerRadius::same(3), Stroke::new(1.0_f32, PANEL_DARK), StrokeKind::Inside);
}

fn ellipse_points(r: Rect, n: usize) -> Vec<Pos2> {
    let c = r.center();
    let (rx, ry) = (r.width() / 2.0, r.height() / 2.0);
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            Pos2::new(c.x + rx * a.cos(), c.y + ry * a.sin())
        })
        .collect()
}

fn oval_section(ui: &mut Ui, params: &PulseParams, state: &GuiState) {
    let p = ui.painter();
    p.add(Shape::closed_line(ellipse_points(OVAL_RECT, 160), Stroke::new(2.5_f32, ORANGE)));
    p.add(Shape::closed_line(ellipse_points(OVAL_RECT.shrink(4.0), 160), Stroke::new(1.0_f32, ORANGE_DIM)));

    // headings
    p.text(Pos2::new(110.0, 48.0), Align2::LEFT_CENTER, "MOD SOURCES", FontId::proportional(11.5), ORANGE);
    p.text(Pos2::new(520.0, 48.0), Align2::RIGHT_CENTER, "DESTINATIONS", FontId::proportional(12.0), ORANGE);

    // currently selected mod slot's source / destination get highlighted
    let src_i = spec_index(&format!("mod{}_source", state.mod_slot + 1));
    let dst_i = spec_index(&format!("mod{}_dest", state.mod_slot + 1));
    let cur_src = params.program_param(src_i).value().clamp(0, 15) as usize;
    let cur_dst = params.program_param(dst_i).value().clamp(0, 15) as usize;

    let list = |p: &egui::Painter, x: f32, items: &[&str; 16], cur: usize| {
        for (i, name) in items.iter().enumerate() {
            let y = 62.0 + i as f32 * 13.4;
            let hl = i == cur;
            if hl {
                p.rect_filled(Rect::from_min_size(Pos2::new(x - 3.0, y - 6.0), Vec2::new(120.0, 13.0)), CornerRadius::same(2), Color32::from_rgba_unmultiplied(0xf0, 0x8c, 0x1e, 40));
            }
            p.text(Pos2::new(x + 12.0, y), Align2::RIGHT_CENTER, format!("{i}"), FontId::monospace(8.5), if hl { ORANGE } else { SILK_DIM });
            p.text(Pos2::new(x + 17.0, y), Align2::LEFT_CENTER, *name, FontId::proportional(9.0), if hl { SILK } else { SILK_DIM });
        }
    };
    list(p, 100.0, &MOD_SOURCES, cur_src);
    list(p, 400.0, &MOD_DESTS, cur_dst);

    // display
    p.rect_filled(DISPLAY_RECT.expand(4.0), CornerRadius::same(4), PANEL_DARK);
    p.rect_filled(DISPLAY_RECT, CornerRadius::same(2), DISPLAY_BG);
    seven_segment(p, DISPLAY_RECT, &state.display);
    p.text(Pos2::new(DISPLAY_RECT.center().x, DISPLAY_RECT.max.y + 12.0), Align2::CENTER_CENTER, "Select                 Value", FontId::proportional(9.0), SILK_DIM);
}

/// 4-digit 7-segment rendering (digits, '-', a few letters, decimal point).
fn seven_segment(p: &egui::Painter, r: Rect, text: &str) {
    let chars: Vec<char> = text.chars().filter(|c| *c != ' ').collect();
    let mut cells: Vec<(char, bool)> = Vec::new();
    for ch in chars {
        if ch == '.' {
            if let Some(last) = cells.last_mut() { last.1 = true; continue; }
        }
        cells.push((ch, false));
    }
    while cells.len() < 3 { cells.insert(0, (' ', false)); }
    let n = cells.len().max(3);
    let dw = (r.width() - 16.0) / n as f32;
    let dh = r.height() - 18.0;
    let seg_w = dw * 0.58;
    let thick = 3.2;
    let on = LED_RED;
    let off = LED_OFF;
    for (i, (ch, dot)) in cells.iter().enumerate() {
        let x0 = r.min.x + 8.0 + i as f32 * dw + (dw - seg_w) / 2.0 - 3.0;
        let y0 = r.min.y + 9.0;
        let segs = segments(*ch);
        let h = dh / 2.0;
        // a b c d e f g
        let lines = [
            (Pos2::new(x0, y0), Pos2::new(x0 + seg_w, y0)),                                   // a
            (Pos2::new(x0 + seg_w, y0), Pos2::new(x0 + seg_w, y0 + h)),                       // b
            (Pos2::new(x0 + seg_w, y0 + h), Pos2::new(x0 + seg_w, y0 + dh)),                  // c
            (Pos2::new(x0, y0 + dh), Pos2::new(x0 + seg_w, y0 + dh)),                         // d
            (Pos2::new(x0, y0 + h), Pos2::new(x0, y0 + dh)),                                  // e
            (Pos2::new(x0, y0), Pos2::new(x0, y0 + h)),                                       // f
            (Pos2::new(x0, y0 + h), Pos2::new(x0 + seg_w, y0 + h)),                           // g
        ];
        for (k, (a, b)) in lines.iter().enumerate() {
            let lit = segs & (1 << k) != 0;
            let sh = 1.6; // slanted italic look
            let a2 = Pos2::new(a.x + sh * (1.0 - (a.y - y0) / dh), a.y);
            let b2 = Pos2::new(b.x + sh * (1.0 - (b.y - y0) / dh), b.y);
            p.line_segment([a2, b2], Stroke::new(thick, if lit { on } else { off }));
            if lit {
                p.line_segment([a2, b2], Stroke::new(thick + 3.0_f32, Color32::from_rgba_unmultiplied(0xff, 0x30, 0x20, 40)));
            }
        }
        let dp = Pos2::new(x0 + seg_w + 5.0, y0 + dh);
        p.circle_filled(dp, 1.8, if *dot { on } else { off });
    }
}

/// Segment bitmask: a=1 b=2 c=4 d=8 e=16 f=32 g=64.
fn segments(c: char) -> u8 {
    match c {
        '0' => 0x3F, '1' => 0x06, '2' => 0x5B, '3' => 0x4F, '4' => 0x66, '5' => 0x6D, '6' => 0x7D, '7' => 0x07, '8' => 0x7F, '9' => 0x6F,
        '-' => 0x40, 'A' | 'a' => 0x77, 'b' => 0x7C, 'C' => 0x39, 'c' => 0x58, 'd' => 0x5E, 'E' | 'e' => 0x79, 'F' | 'f' => 0x71,
        'H' => 0x76, 'h' => 0x74, 'L' => 0x38, 'n' => 0x54, 'o' => 0x5C, 'O' => 0x3F, 'P' | 'p' => 0x73, 'r' | 'R' => 0x50,
        'S' | 's' => 0x6D, 't' => 0x78, 'u' | 'U' => 0x3E, 'y' => 0x6E, 'i' | 'I' => 0x04, 'G' | 'g' => 0x3D, 'J' => 0x1E,
        '+' => 0x00, _ => 0x00,
    }
}

fn round_key(ui: &mut Ui, center: Pos2, r: f32, color: Color32, glyph: &str) -> egui::Response {
    let resp = ui.allocate_rect(Rect::from_center_size(center, Vec2::splat(r * 2.0)), Sense::click());
    let p = ui.painter();
    p.circle_filled(center + Vec2::new(0.0, 1.5), r + 1.0, PANEL_DARK);
    let c = if resp.is_pointer_button_down_on() { color.gamma_multiply(0.7) } else if resp.hovered() { color.gamma_multiply(1.15) } else { color };
    p.circle_filled(center, r, c);
    p.circle_stroke(center, r, Stroke::new(1.0_f32, Color32::from_black_alpha(120)));
    p.circle_filled(center - Vec2::new(0.0, r * 0.35), r * 0.45, Color32::from_white_alpha(18));
    if !glyph.is_empty() {
        p.text(center, Align2::CENTER_CENTER, glyph, FontId::proportional(13.0), Color32::from_rgb(0x1a, 0x1a, 0x1a));
    }
    resp
}

fn legend(ui: &Ui, pos: Pos2, main: &str, shift: &str) {
    let p = ui.painter();
    p.text(pos, Align2::CENTER_CENTER, main, FontId::proportional(10.0), SILK);
    if !shift.is_empty() {
        p.text(pos + Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, shift, FontId::proportional(10.0), ORANGE);
    }
}

fn keys_section(ui: &mut Ui, shared: &Shared, state: &mut GuiState, now: f64) -> bool {
    let mut compare_requested = false;
    let act = shared.midi_activity.load(Ordering::Relaxed);
    if act != state.last_activity {
        state.last_activity = act;
        state.activity_at = now;
    }
    // ▼ ▲ scroll keys under the display
    let y = 326.0;
    let down = round_key(ui, Pos2::new(262.0, y), 15.0, KEY_GREY, "▼");
    legend(ui, Pos2::new(262.0, y + 27.0), "", "Store");
    let up = round_key(ui, Pos2::new(362.0, y), 15.0, KEY_GREY, "▲");
    legend(ui, Pos2::new(362.0, y + 27.0), "", "Compare");
    // On the editor, ▼/▲ step the lit matrix row (hardware: program select).
    if down.clicked() { state.row = (state.row + 1) % ROWS.len(); }
    if up.clicked() {
        if state.shift {
            compare_requested = true;
        } else {
            state.row = (state.row + ROWS.len() - 1) % ROWS.len();
        }
    }

    // Shift and Mode keys, MIDI LED
    let shift = round_key(ui, Pos2::new(470.0, y), 15.0, if state.shift { ORANGE } else { KEY_GREY }, "");
    legend(ui, Pos2::new(470.0, y + 27.0), "", "Shift");
    if shift.clicked() { state.shift = !state.shift; }
    let mode = round_key(ui, Pos2::new(540.0, y), 15.0, KEY_BLUE, "");
    legend(ui, Pos2::new(540.0, y + 27.0), "Mode", "Dump");
    if mode.clicked() { state.row = (state.row + 1) % ROWS.len(); }

    let p = ui.painter();
    let midi_on = now - state.activity_at < 0.08;
    p.circle_filled(Pos2::new(612.0, 326.0), 3.5, if midi_on { LED_RED } else { LED_OFF });
    p.text(Pos2::new(612.0, 340.0), Align2::CENTER_CENTER, "MIDI", FontId::proportional(9.0), SILK_DIM);
    // Compare indicator: ▲ key glows while the reference program is in the edit buffer
    if state.compare_backup.is_some() {
        p.circle_stroke(Pos2::new(362.0, y), 17.0, Stroke::new(2.0_f32, ORANGE));
    }
    compare_requested
}

fn logos(ui: &mut Ui) {
    let p = ui.painter();
    // "Pulse" wordmark, orange italic-ish with orange underline flare
    let pos = Pos2::new(60.0, 420.0);
    p.text(pos + Vec2::new(2.0, 2.0), Align2::LEFT_CENTER, "Pulse", FontId::proportional(54.0), Color32::from_black_alpha(90));
    p.text(pos, Align2::LEFT_CENTER, "Pulse", FontId::proportional(54.0), ORANGE);
    p.text(pos + Vec2::new(150.0, -14.0), Align2::LEFT_CENTER, "+", FontId::proportional(34.0), SILK);
    let mut x = 62.0;
    for ch in "SYNTHESIZER".chars() {
        p.text(Pos2::new(x, 460.0), Align2::LEFT_CENTER, ch.to_string(), FontId::proportional(11.0), SILK);
        x += 14.5;
    }
    // waldorf emblem + wordmark
    let c = Pos2::new(392.0, 500.0);
    p.circle_stroke(c, 9.0, Stroke::new(2.0_f32, SILK));
    p.add(Shape::line(
        (0..=12).map(|i| { let t = i as f32 / 12.0; Pos2::new(c.x - 7.0 + 14.0 * t, c.y + (t * std::f32::consts::TAU).sin() * 4.0) }).collect(),
        Stroke::new(1.6_f32, SILK),
    ));
    p.text(c + Vec2::new(16.0, 0.0), Align2::LEFT_CENTER, "waldorf", FontId::proportional(22.0), SILK);
}

fn matrix(ui: &mut Ui, params: &PulseParams, setter: &ParamSetter, state: &mut GuiState, now: f64) {
    for (ri, row) in ROWS.iter().enumerate() {
        let y = MATRIX_Y + ri as f32 * ROW_H;
        // row LED
        let led = Pos2::new(LED_X, y + ROW_H / 2.0);
        let lit = ri == state.row;
        let blink = lit && state.shift && (now * 3.0).fract() < 0.5;
        let led_resp = ui.allocate_rect(Rect::from_center_size(led, Vec2::splat(14.0)), Sense::click());
        if led_resp.clicked() { state.row = ri; }
        let p = ui.painter();
        p.circle_filled(led, 4.5, PANEL_DARK);
        p.circle_filled(led, 3.2, if lit && !blink { LED_RED } else { LED_OFF });
        if lit && !blink {
            p.circle_filled(led, 7.0, Color32::from_rgba_unmultiplied(0xff, 0x30, 0x20, 28));
        }
        // row name box
        let nb = Rect::from_min_size(Pos2::new(MATRIX_X + 6.0 * COL_W + 6.0, y + 4.0), Vec2::new(NAME_W, ROW_H - 8.0));
        let name_resp = ui.allocate_rect(nb, Sense::click());
        if name_resp.clicked() { state.row = ri; }
        // section lock, right of the row name
        let lock_c = Pos2::new(nb.right() + 14.0, nb.center().y);
        let lock_resp = ui.allocate_rect(Rect::from_center_size(lock_c, Vec2::splat(18.0)), Sense::click())
            .on_hover_text("Lock this section: Load / Init / Random leave it untouched");
        if lock_resp.clicked() { state.locks[ri] = !state.locks[ri]; }
        let locked = state.locks[ri];
        let p = ui.painter();
        let body = Rect::from_center_size(lock_c + Vec2::new(0.0, 2.5), Vec2::new(10.0, 8.0));
        p.rect_filled(body, 1.5, if locked { ORANGE } else { Color32::from_gray(110) });
        let sh = if locked { Vec2::new(0.0, -4.5) } else { Vec2::new(3.0, -5.5) };
        p.circle_stroke(lock_c + sh, 3.5, Stroke::new(1.6_f32, if locked { ORANGE } else { Color32::from_gray(110) }));
        p.rect_filled(Rect::from_min_max(lock_c + sh + Vec2::new(-5.0, 0.0), lock_c + sh + Vec2::new(5.0, 3.0)), 0.0, PANEL_DARK);
        let p = ui.painter();
        if row.orange {
            p.rect_filled(nb, CornerRadius::same(2), ORANGE);
            p.text(nb.center(), Align2::CENTER_CENTER, row.name, FontId::proportional(11.0), PANEL_DARK);
        } else {
            p.rect_filled(nb, CornerRadius::same(2), if lit { SILK } else { Color32::TRANSPARENT });
            p.rect_stroke(nb, CornerRadius::same(2), Stroke::new(1.0_f32, SILK), StrokeKind::Inside);
            p.text(nb.center(), Align2::CENTER_CENTER, row.name, FontId::proportional(11.0), if lit { PANEL_DARK } else { SILK });
        }
        // cells
        for (ci, cell) in row.cells.iter().enumerate() {
            let r = cell_rect(ri, ci);
            let p = ui.painter();
            p.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0_f32, SILK_DIM.gamma_multiply(0.8)), StrokeKind::Inside);
            if cell.main.0 == Slot::None && cell.shift.0 == Slot::None {
                continue;
            }
            draw_cell(ui, r, cell, params, setter, state, now, ri);
        }
    }
}

fn draw_cell(ui: &mut Ui, r: Rect, cell: &Cell, params: &PulseParams, setter: &ParamSetter, state: &mut GuiState, now: f64, ri: usize) {
    let p = ui.painter();
    let has_shift = cell.shift.0 != Slot::None;
    // legend line: "Main / Shift"
    let f = FontId::proportional(10.5);
    let main_w = p.layout_no_wrap(cell.main.1.to_string(), f.clone(), SILK).size().x;
    let x = r.min.x + 5.0;
    let ly = r.min.y + 9.0;
    p.text(Pos2::new(x, ly), Align2::LEFT_CENTER, cell.main.1, f.clone(), SILK);
    if has_shift {
        p.text(Pos2::new(x + main_w + 2.0, ly), Align2::LEFT_CENTER, "/", f.clone(), SILK_DIM);
        p.text(Pos2::new(x + main_w + 8.0, ly), Align2::LEFT_CENTER, cell.shift.1, f.clone(), ORANGE);
    }
    // value readouts
    let vy = r.min.y + 18.0;
    let vh = ROW_H - 22.0;
    if has_shift {
        let half = (r.width() - 10.0) / 2.0;
        value_box(ui, Rect::from_min_size(Pos2::new(r.min.x + 4.0, vy), Vec2::new(half - 1.0, vh)), cell.main.0, SILK, params, setter, state, now, ri, 0);
        value_box(ui, Rect::from_min_size(Pos2::new(r.min.x + 5.0 + half, vy), Vec2::new(half - 1.0, vh)), cell.shift.0, ORANGE, params, setter, state, now, ri, 1);
    } else {
        value_box(ui, Rect::from_min_size(Pos2::new(r.min.x + 4.0, vy), Vec2::new(r.width() - 8.0, vh)), cell.main.0, SILK, params, setter, state, now, ri, 0);
    }
}

#[allow(clippy::too_many_arguments)]
fn value_box(ui: &mut Ui, r: Rect, slot: Slot, color: Color32, params: &PulseParams, setter: &ParamSetter, state: &mut GuiState, now: f64, ri: usize, which: usize) {
    let resp = ui.allocate_rect(r, Sense::click_and_drag());
    let id = Id::new(("cell", ri, r.min.x as i32, which));
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(2), VALUE_BG);
    let hovered = resp.hovered() || resp.dragged();
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0_f32, if hovered { color } else { Color32::from_white_alpha(14) }), StrokeKind::Inside);

    if resp.clicked() || resp.drag_started() {
        state.row = ri;
    }

    if slot == Slot::ModSel {
        let txt = format!("Mod {}", state.mod_slot + 1);
        p.text(r.center(), Align2::CENTER_CENTER, txt, FontId::monospace(10.5), color);
        if resp.clicked() { state.mod_slot = (state.mod_slot + 1) % 4; }
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if resp.hovered() && scroll != 0.0 {
            state.mod_slot = ((state.mod_slot as i32 - scroll.signum() as i32).rem_euclid(4)) as usize;
        }
        return;
    }

    let Some((param, sp)) = resolve(slot, params, state) else { return };
    let (lo, hi) = range_of(param);
    let txt = value_text(param, sp);
    p.text(r.center(), Align2::CENTER_CENTER, &txt, FontId::monospace(10.5), color);

    if is_enum(sp) {
        p.text(Pos2::new(r.max.x - 5.0, r.center().y), Align2::RIGHT_CENTER, "▾", FontId::proportional(9.0), color.gamma_multiply(0.7));
        if resp.clicked() {
            state.popup = Some((id, r));
        }
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if resp.hovered() && scroll != 0.0 {
            let v = (param.value() - scroll.signum() as i32).clamp(lo, hi);
            set(param, setter, v);
            if let Some(s) = sp { show_value(state, s, v, now); }
        }
        return;
    }

    if resp.drag_started() { setter.begin_set_parameter(param); }
    if resp.dragged() {
        let d = resp.drag_delta();
        let fine = ui.input(|i| i.modifiers.shift);
        let step = if fine { 0.12 } else { 0.5 };
        let acc_id = id.with("acc");
        let acc: f32 = ui.ctx().data_mut(|d| *d.get_temp_mut_or(acc_id, 0.0f32));
        let mut total = acc - d.y * step + d.x * step * 0.5;
        let whole = total.trunc() as i32;
        total -= whole as f32;
        ui.ctx().data_mut(|d| d.insert_temp(acc_id, total));
        if whole != 0 {
            let v = (param.value() + whole).clamp(lo, hi);
            setter.set_parameter(param, v);
            if let Some(s) = sp { show_value(state, s, v, now); } else { state.display = format!("{v:>3}"); state.display_at = now; }
        }
    }
    if resp.drag_stopped() { setter.end_set_parameter(param); }
    if resp.double_clicked() {
        let v = param.default_plain_value();
        set(param, setter, v);
        if let Some(s) = sp { show_value(state, s, v, now); }
    }
    let scroll = ui.input(|i| i.raw_scroll_delta.y);
    if resp.hovered() && scroll != 0.0 {
        let v = (param.value() + scroll.signum() as i32).clamp(lo, hi);
        set(param, setter, v);
        if let Some(s) = sp { show_value(state, s, v, now); }
    }
}

/// Enum chooser anchored to a value box.
fn popup_menu(ui: &mut Ui, params: &PulseParams, setter: &ParamSetter, state: &mut GuiState, now: f64) {
    let Some((id, anchor)) = state.popup else { return };
    // Find which slot this anchor belongs to by re-walking the matrix.
    let mut target: Option<Slot> = None;
    'outer: for (ri, row) in ROWS.iter().enumerate() {
        for (ci, cell) in row.cells.iter().enumerate() {
            let r = cell_rect(ri, ci);
            if r.contains(anchor.center()) {
                let has_shift = cell.shift.0 != Slot::None;
                target = Some(if has_shift && anchor.center().x > r.center().x { cell.shift.0 } else { cell.main.0 });
                break 'outer;
            }
        }
    }
    let Some(slot) = target else { state.popup = None; return };
    let Some((param, Some(sp))) = resolve(slot, params, state) else { state.popup = None; return };
    let (lo, hi) = sp.raw_range();
    let current = param.value().clamp(lo as i32, hi as i32) as u8;

    let mut close = false;
    let area = egui::Area::new(id.with("popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(anchor.min.x, anchor.max.y + 2.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .fill(PANEL_DARK)
                .stroke(Stroke::new(1.0_f32, ORANGE))
                .show(ui, |ui| {
                    ui.set_min_width(anchor.width().max(110.0));
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        for raw in lo..=hi {
                            let label = egui::RichText::new(sp.display(raw)).size(11.0).color(if raw == current { ORANGE } else { SILK });
                            if ui.selectable_label(raw == current, label).clicked() {
                                set(param, setter, raw as i32);
                                show_value(state, sp, raw as i32, now);
                                close = true;
                            }
                        }
                    });
                });
        });
    let clicked_outside = ui.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() && !anchor.contains(ui.input(|i| i.pointer.interact_pos().unwrap_or(Pos2::ZERO)));
    if close || clicked_outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.popup = None;
    }
}

fn pots(ui: &mut Ui, params: &PulseParams, setter: &ParamSetter, state: &mut GuiState, now: f64) {
    let row = &ROWS[state.row];
    for ci in 0..6 {
        let center = Pos2::new(MATRIX_X + ci as f32 * COL_W + COL_W / 2.0, POT_Y);
        let cell = &row.cells[ci];
        let (slot, label) = if state.shift && cell.shift.0 != Slot::None { cell.shift } else { cell.main };
        let bound = resolve(slot, params, state);
        knob(ui, center, POT_R, bound, label, state.shift && cell.shift.0 != Slot::None, setter, state, now, ci);
    }
}

#[allow(clippy::too_many_arguments)]
fn knob(ui: &mut Ui, center: Pos2, r: f32, bound: Option<(&IntParam, Option<&'static ParamSpec>)>, label: &str, shifted: bool, setter: &ParamSetter, state: &mut GuiState, now: f64, ci: usize) {
    let rect = Rect::from_center_size(center, Vec2::splat(r * 2.0 + 10.0));
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let p = ui.painter();
    // recess + cap
    p.circle_filled(center + Vec2::new(0.0, 2.0), r + 4.0, PANEL_DARK);
    p.circle_filled(center, r + 2.0, Color32::from_rgb(0x15, 0x17, 0x1c));
    p.circle_filled(center, r, KNOB_CAP_DARK);
    p.circle_filled(center - Vec2::new(0.0, 1.0), r - 1.5, KNOB_CAP);
    p.circle_filled(center - Vec2::new(0.0, r * 0.3), r * 0.55, Color32::from_white_alpha(22));
    // tick scale
    for i in 0..=10 {
        let a = 0.75 * std::f32::consts::PI + 1.5 * std::f32::consts::PI * i as f32 / 10.0;
        let dir = Vec2::new(a.cos(), a.sin());
        p.line_segment([center + dir * (r + 6.0), center + dir * (r + 10.0)], Stroke::new(1.0_f32, SILK_DIM));
    }

    let Some((param, sp)) = bound else {
        p.circle_filled(center, r * 0.08, Color32::from_black_alpha(100));
        return;
    };
    let (lo, hi) = range_of(param);
    let norm = (param.value() - lo) as f32 / (hi - lo).max(1) as f32;
    let a = 0.75 * std::f32::consts::PI + 1.5 * std::f32::consts::PI * norm;
    let dir = Vec2::new(a.cos(), a.sin());
    p.line_segment([center + dir * (r * 0.35), center + dir * (r * 0.92)], Stroke::new(3.0_f32, Color32::from_rgb(0x1a, 0x1b, 0x20)));
    if resp.hovered() || resp.dragged() {
        p.circle_stroke(center, r + 3.0, Stroke::new(1.5_f32, if shifted { ORANGE } else { SILK }));
    }
    // label + value under the pot
    p.text(center + Vec2::new(0.0, r + 20.0), Align2::CENTER_CENTER, label, FontId::proportional(10.0), if shifted { ORANGE } else { SILK_DIM });
    p.text(center + Vec2::new(0.0, r + 33.0), Align2::CENTER_CENTER, value_text(param, sp), FontId::monospace(10.5), SILK);

    if resp.drag_started() { setter.begin_set_parameter(param); }
    if resp.dragged() {
        let d = resp.drag_delta();
        let fine = ui.input(|i| i.modifiers.shift);
        let step = if fine { 0.12 } else { 0.5 };
        let acc_id = Id::new(("pot", ci));
        let acc: f32 = ui.ctx().data_mut(|d| *d.get_temp_mut_or(acc_id, 0.0f32));
        let mut total = acc - d.y * step + d.x * step * 0.5;
        let whole = total.trunc() as i32;
        total -= whole as f32;
        ui.ctx().data_mut(|d| d.insert_temp(acc_id, total));
        if whole != 0 {
            let v = (param.value() + whole).clamp(lo, hi);
            setter.set_parameter(param, v);
            if let Some(s) = sp { show_value(state, s, v, now); } else { state.display = format!("{v:>3}"); state.display_at = now; }
        }
    }
    if resp.drag_stopped() { setter.end_set_parameter(param); }
    if resp.double_clicked() {
        let v = param.default_plain_value();
        set(param, setter, v);
        if let Some(s) = sp { show_value(state, s, v, now); }
    }
    let scroll = ui.input(|i| i.raw_scroll_delta.y);
    if resp.hovered() && scroll != 0.0 {
        let v = (param.value() + scroll.signum() as i32).clamp(lo, hi);
        set(param, setter, v);
        if let Some(s) = sp { show_value(state, s, v, now); }
    }
}

// ---------------------------------------------------------------------------
// Utility strip (below the panel): patch name, ports, librarian actions
// ---------------------------------------------------------------------------

fn utility_strip(ui: &mut Ui, params: &PulseParams, shared: &Shared, setter: &ParamSetter, state: &mut GuiState, now: f64) {
    if now - state.last_scan > 3.0 {
        state.inputs = midi_io::list_inputs();
        state.outputs = midi_io::list_outputs();
        state.last_scan = now;
    }
    let rect = Rect::from_min_max(Pos2::new(8.0, 538.0), Pos2::new(WIDTH as f32 - 8.0, HEIGHT as f32 - 8.0));
    ui.painter().rect_filled(rect, CornerRadius::same(3), PANEL_DARK);

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(14.0, 6.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.visuals_mut().override_text_color = Some(SILK);
    child.spacing_mut().item_spacing.x = 8.0;
    let ui = &mut child;

    ui.colored_label(SILK_DIM, "Patch");
    let mut name = params.patch_name.read().clone();
    if ui.add(egui::TextEdit::singleline(&mut name).desired_width(150.0)).changed() {
        *params.patch_name.write() = name;
    }
    ui.add_space(10.0);
    ui.colored_label(SILK_DIM, "To Pulse");
    port_combo(ui, "out", &state.outputs, &params.midi_out_port, |n| shared.midi.open_output(n), &mut state.status, &shared.midi);
    ui.colored_label(SILK_DIM, "From Pulse");
    port_combo(ui, "in", &state.inputs, &params.midi_in_port, |n| shared.midi.open_input(n), &mut state.status, &shared.midi);
    let mut host = params.host_midi_out.value();
    if ui.checkbox(&mut host, "Host MIDI out").changed() {
        setter.begin_set_parameter(&params.host_midi_out);
        setter.set_parameter(&params.host_midi_out, host);
        setter.end_set_parameter(&params.host_midi_out);
    }
    ui.add_space(10.0);
    if ui.button("Send patch").on_hover_text("Program Dump → edit buffer").clicked() {
        shared.recall_pending.store(true, Ordering::Relaxed);
        state.status = "sent program dump".into();
    }
    if ui.button("Request patch").on_hover_text("Controller dump request").clicked() {
        let dev = params.device_id.value() as u8;
        let ok = shared.midi.send(&sysex::simple_request(dev, sysex::Func::ControllerDumpRequest));
        state.status = if ok { "requested controller dump".into() } else { "no MIDI output open".into() };
    }
    if ui.selectable_label(state.library_open, "Library").clicked() {
        state.library_open = !state.library_open;
    }
    if ui.selectable_label(state.setup_open, "Setup").on_hover_text("Global / CV-Gate / Polyphony parameters").clicked() {
        state.setup_open = !state.setup_open;
    }
    if ui.button("Init").on_hover_text("Default values (locked sections are kept)").clicked() {
        let mut data = [0u8; spec::NUM_PARAMS];
        for (i, d) in data.iter_mut().enumerate() {
            *d = spec::PARAMS[i].default_raw();
        }
        apply_program(params, setter, state, &data, true);
        state.reference = Some(params.snapshot());
        state.display = "Init".into();
        state.display_at = now;
    }
    if ui.button("Random").on_hover_text("Randomise every parameter of the unlocked sections").clicked() {
        randomize(params, setter, state, now);
    }
    if ui.selectable_label(state.compare_backup.is_some(), "Compare").on_hover_text("A/B with the last loaded / received / init patch (also Shift + ▲)").clicked() {
        toggle_compare(params, setter, state, now);
    }
    if ui.button("Set ref").on_hover_text("Use the current edit as the Compare reference").clicked() {
        state.reference = Some(params.snapshot());
        state.status = "compare reference set".into();
    }
    ui.add_space(10.0);
    ui.colored_label(SILK_DIM, &state.status);
}

fn port_combo(
    ui: &mut Ui,
    id: &str,
    ports: &[String],
    persisted: &parking_lot::RwLock<String>,
    open: impl Fn(&str) -> Result<(), String>,
    status: &mut String,
    midi: &MidiIo,
) {
    let current = persisted.read().clone();
    let mut chosen: Option<String> = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(if current.is_empty() { "— none —".to_string() } else { current.clone() })
        .width(190.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(current.is_empty(), "— none —").clicked() {
                chosen = Some(String::new());
            }
            for p in ports {
                if ui.selectable_label(&current == p, p).clicked() {
                    chosen = Some(p.clone());
                }
            }
        });
    if let Some(name) = chosen {
        *persisted.write() = name.clone();
        if name.is_empty() {
            if id == "out" { *midi.out_name.lock() = None; } else { *midi.in_name.lock() = None; }
        } else {
            match open(&name) {
                Ok(()) => *status = format!("opened {name}"),
                Err(e) => *status = format!("{name}: {e}"),
            }
        }
    }
}


// ---------------------------------------------------------------------------
// Setup window: Global, CV/Gate (Pulse+), Polyphony stack — Phase 5
// ---------------------------------------------------------------------------

fn setup_window(ui: &mut Ui, params: &PulseParams, shared: &Shared, state: &mut GuiState) {
    if !state.setup_open {
        return;
    }
    let dev = params.device_id.value() as u8;
    let mut open = true;
    egui::Window::new("Setup — Global · CV/Gate (Pulse+) · Polyphony")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_pos(Pos2::new(40.0, 20.0))
        .frame(egui::Frame::window(ui.style()).fill(PANEL_DARK).stroke(Stroke::new(1.5_f32, ORANGE)))
        .show(ui.ctx(), |ui| {
            ui.visuals_mut().override_text_color = Some(SILK);
            ui.spacing_mut().slider_width = 180.0;
            let mut d: DeviceSetup = params.device_setup.read().clone();
            let before = d.clone();
            ui.horizontal_top(|ui| {
                // ---- Global ----
                ui.vertical(|ui| {
                    ui.colored_label(ORANGE, "GLOBAL");
                    ui.colored_label(SILK_DIM, if d.global_known { "from hardware" } else { "not yet read from hardware" });
                    egui::Grid::new("glb").num_columns(2).spacing(Vec2::new(10.0, 6.0)).show(ui, |ui| {
                        let mut sp = d.global.startup_program as i32 + 1;
                        ui.label("Startup program");
                        ui.add(egui::Slider::new(&mut sp, 1..=100).custom_formatter(|v, _| if v as i32 == 100 { "P.rn (random)".into() } else { format!("P.{:02}", v as i32) }));
                        d.global.startup_program = (sp - 1) as u8;
                        ui.end_row();
                        let mut mt = d.global.master_tune.clamp(54, 74) as i32;
                        ui.label("Master tune");
                        ui.add(egui::Slider::new(&mut mt, 54..=74).custom_formatter(|v, _| format!("{} Hz", setup::master_tune_hz(v as u8))));
                        d.global.master_tune = mt as u8;
                        ui.end_row();
                        let mut cx = d.global.control_x as i32;
                        ui.label("Control X");
                        ui.add(egui::Slider::new(&mut cx, 0..=127).custom_formatter(|v, _| format!("CC {}", v as i32)));
                        d.global.control_x = cx as u8;
                        ui.end_row();
                        let mut mc = d.global.midi_channel.min(33) as i32;
                        ui.label("MIDI channel");
                        ui.add(egui::Slider::new(&mut mc, 0..=33).custom_formatter(|v, _| setup::midi_channel_text(v as u8)));
                        d.global.midi_channel = mc as u8;
                        ui.end_row();
                        let mut id = d.global.device_id.min(126) as i32;
                        ui.label("Device ID");
                        ui.add(egui::Slider::new(&mut id, 0..=126));
                        d.global.device_id = id as u8;
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Request").clicked() {
                            shared.midi.send(&sysex::simple_request(dev, sysex::Func::GlobalDumpRequest));
                            state.status = "requested global dump".into();
                        }
                        if ui.button("Send").on_hover_text("Writes the Pulse's global parameters (incl. MIDI channel and Device ID!)").clicked() {
                            shared.midi.send(&sysex::global_dump(dev, &d.global));
                            state.status = "sent global dump".into();
                        }
                    });
                    ui.add_space(6.0);
                    ui.colored_label(SILK_DIM, "After changing MIDI channel / Device ID here,\nupdate the plugin's own Ch / ID to match.");
                });
                ui.separator();
                // ---- CV/Gate ----
                ui.vertical(|ui| {
                    ui.colored_label(ORANGE, "CV / GATE  (Pulse+)");
                    ui.colored_label(SILK_DIM, if d.cvgate_known { "from hardware" } else { "not yet read from hardware" });
                    egui::Grid::new("cvg").num_columns(2).spacing(Vec2::new(10.0, 6.0)).show(ui, |ui| {
                        let mut ch = d.cvgate.channel.min(16) as i32;
                        ui.label("CV/Gate channel");
                        ui.add(egui::Slider::new(&mut ch, 0..=16).custom_formatter(|v, _| if v as i32 == 0 { "off".into() } else { format!("{}", v as i32) }));
                        d.cvgate.channel = ch as u8;
                        ui.end_row();
                        let mut a = d.cvgate.cv_in_adjust as i32 - 64;
                        ui.label("CV in adjust");
                        ui.add(egui::Slider::new(&mut a, -64..=63));
                        d.cvgate.cv_in_adjust = (a + 64) as u8;
                        ui.end_row();
                        let mut t = d.cvgate.cv_in_transpose.min(72) as i32 - 36;
                        ui.label("CV in transpose");
                        ui.add(egui::Slider::new(&mut t, -36..=36).custom_formatter(|v, _| format!("{:+} st", v as i32)));
                        d.cvgate.cv_in_transpose = (t + 36) as u8;
                        ui.end_row();
                        ui.label("Gate in polarity");
                        enum_combo(ui, "gip", &mut d.cvgate.gate_in_polarity, &setup::GATE_IN_POLARITY);
                        ui.end_row();
                        ui.label("Gate out polarity");
                        enum_combo(ui, "gop", &mut d.cvgate.gate_out_polarity, &setup::GATE_OUT_POLARITY);
                        ui.end_row();
                        ui.label("CV out curve");
                        enum_combo(ui, "coc", &mut d.cvgate.cv_out_curve, &setup::CV_OUT_CURVE);
                        ui.end_row();
                        let mut oa = d.cvgate.cv_out_adjust as i32 - 64;
                        ui.label("CV out adjust");
                        ui.add(egui::Slider::new(&mut oa, -64..=63));
                        d.cvgate.cv_out_adjust = (oa + 64) as u8;
                        ui.end_row();
                        let mut oo = d.cvgate.cv_out_offset as i32 - 64;
                        ui.label("CV out offset");
                        ui.add(egui::Slider::new(&mut oo, -64..=63));
                        d.cvgate.cv_out_offset = (oo + 64) as u8;
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Request").clicked() {
                            shared.midi.send(&sysex::simple_request(dev, sysex::Func::CvGateDumpRequest));
                            state.status = "requested CV/Gate dump".into();
                        }
                        if ui.button("Send").clicked() {
                            shared.midi.send(&sysex::cvgate_dump(dev, &d.cvgate));
                            state.status = "sent CV/Gate dump".into();
                        }
                    });
                });
                ui.separator();
                // ---- Polyphony ----
                ui.vertical(|ui| {
                    ui.colored_label(ORANGE, "POLYPHONY  (stacked Pulses)");
                    ui.colored_label(SILK_DIM, if d.poly_known { "from hardware" } else { "not yet read from hardware" });
                    egui::Grid::new("poly").num_columns(2).spacing(Vec2::new(10.0, 6.0)).show(ui, |ui| {
                        let mut n = d.stack_count.clamp(1, 12) as i32;
                        ui.label("Pulses in stack");
                        ui.add(egui::Slider::new(&mut n, 1..=12));
                        d.stack_count = n as u8;
                        ui.end_row();
                        let mut pos = d.stack_position.clamp(1, d.stack_count) as i32;
                        ui.label("This unit is #");
                        ui.add(egui::Slider::new(&mut pos, 1..=d.stack_count as i32));
                        d.stack_position = pos as u8;
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Request").clicked() {
                            shared.midi.send(&sysex::simple_request(dev, sysex::Func::PolyphonyDumpRequest));
                            state.status = "requested polyphony dump".into();
                        }
                        if ui.button("Send").clicked() {
                            shared.midi.send(&sysex::polyphony_dump(dev, d.stack_count - 1, d.stack_position - 1));
                            state.status = "sent polyphony dump".into();
                        }
                    });
                    ui.add_space(6.0);
                    ui.colored_label(SILK_DIM, "Each unit in a stack needs its own Device ID.\nTo address all units at once set the plugin's\nDev ID to 127 (broadcast).");
                    ui.add_space(12.0);
                    ui.colored_label(ORANGE, "ALL DUMP");
                    if ui.button("Request everything").on_hover_text("Global, polyphony, CV/Gate, then all 40 user programs").clicked() {
                        shared.midi.send(&sysex::simple_request(dev, sysex::Func::GlobalDumpRequest));
                        shared.midi.send(&sysex::simple_request(dev, sysex::Func::PolyphonyDumpRequest));
                        shared.midi.send(&sysex::simple_request(dev, sysex::Func::CvGateDumpRequest));
                        state.queue.extend((0..SLOTS).map(Job::Request));
                        state.status = "requested all dumps".into();
                    }
                });
            });
            if d != before {
                *params.device_setup.write() = d;
            }
            ui.separator();
            ui.colored_label(SILK_DIM, &state.status);
        });
    state.setup_open = open;
}

fn enum_combo(ui: &mut Ui, id: &str, value: &mut u8, names: &[&str]) {
    let cur = (*value as usize).min(names.len() - 1);
    egui::ComboBox::from_id_salt(id).selected_text(names[cur]).width(150.0).show_ui(ui, |ui| {
        for (i, n) in names.iter().enumerate() {
            if ui.selectable_label(i == cur, *n).clicked() {
                *value = i as u8;
            }
        }
    });
}
