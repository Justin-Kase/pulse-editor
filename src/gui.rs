//! egui editor laid out after the Pulse front panel / AURA editor: a dark
//! panel of labelled sections (OSC 1–3, MIX, LFO, ENV 1/2, MOD, VCF, VCA, ARP)
//! with knobs for continuous values and drop-downs for switches, plus a header
//! with patch name, MIDI port selection and send/request buttons.
//!
//! The GUI is also where hardware → plugin sync completes: values the audio
//! thread received from the Pulse (`hw_values`) are written into the host
//! parameters here, because nih-plug only allows parameter writes via
//! `ParamSetter` on the GUI thread.

use crate::midi_io::{self, MidiIo};
use crate::params::PulseParams;
use crate::spec::{self, Kind, ParamSpec};
use crate::sysex;
use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use nih_plug_egui::{create_egui_editor, EguiState};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;

pub const WIDTH: u32 = 1180;
pub const HEIGHT: u32 = 800;

const PANEL: Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22);
const SECTION: Color32 = Color32::from_rgb(0x27, 0x28, 0x2c);
const SECTION_EDGE: Color32 = Color32::from_rgb(0x3a, 0x3b, 0x40);
const KNOB: Color32 = Color32::from_rgb(0x44, 0x46, 0x4c);
const KNOB_RING: Color32 = Color32::from_rgb(0x5a, 0x5c, 0x63);
const ACCENT: Color32 = Color32::from_rgb(0xf0, 0x8a, 0x24); // Waldorf orange
const TEXT: Color32 = Color32::from_rgb(0xe8, 0xe8, 0xea);
const TEXT_DIM: Color32 = Color32::from_rgb(0x9a, 0x9b, 0xa2);

/// Shared with the audio thread.
pub struct Shared {
    pub midi: Arc<MidiIo>,
    pub hw_values: Arc<[AtomicI32; spec::NUM_PARAMS]>,
    pub hw_dirty: Arc<AtomicBool>,
    pub recall_pending: Arc<AtomicBool>,
}

#[derive(Default)]
struct GuiState {
    inputs: Vec<String>,
    outputs: Vec<String>,
    last_scan: f64,
    status: String,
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
            sync_from_hardware(&params, &shared, setter);
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(PANEL)).show(ctx, |ui| {
                draw(ui, &params, &shared, setter, state);
            });
        },
    )
}

/// Push values received from the Pulse into the host parameters.
fn sync_from_hardware(params: &PulseParams, shared: &Shared, setter: &ParamSetter) {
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
        }
    }
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

struct Section {
    title: &'static str,
    rect: Rect,
    /// (param id, short label); laid out left→right, wrapping every `cols`.
    items: &'static [(&'static str, &'static str)],
    cols: usize,
}

const COL_W: f32 = 74.0;
const ROW_H: f32 = 92.0;
const GAP: f32 = 8.0;
const VGAP: f32 = 10.0;

fn sections() -> Vec<Section> {
    let x0 = 14.0;
    let w = |n: usize| n as f32 * COL_W + 16.0;
    let h = |rows: usize| rows as f32 * ROW_H + 18.0;
    let y1 = 92.0;
    let y2 = y1 + h(1) + VGAP;
    let y3 = y2 + h(1) + VGAP;
    let y4 = y3 + h(1) + VGAP;
    let y5 = y4 + h(1) + VGAP;
    let r = |x: f32, y: f32, cols: usize, rows: usize| Rect::from_min_size(Pos2::new(x, y), Vec2::new(w(cols), h(rows)));
    let mut v = Vec::new();
    let mut row = |y: f32, specs: Vec<(&'static str, usize, usize, &'static [(&'static str, &'static str)])>| {
        let mut x = x0;
        for (title, cols, rows, items) in specs {
            v.push(Section { title, rect: r(x, y, cols, rows), items, cols });
            x += w(cols) + GAP;
        }
    };
    row(y1, vec![
        ("OSC 1", 4, 1, &[("osc1_semitone", "Semitone"), ("osc1_tune", "Tune"), ("osc1_shape", "Shape"), ("osc1_pw", "PW")]),
        ("OSC 2", 6, 1, &[("osc2_semitone", "Semitone"), ("osc2_tune", "Tune"), ("osc2_shape", "Shape"), ("osc2_pw", "PW"), ("osc2_keytrack", "Keytrack"), ("osc2_sync", "Sync")]),
        ("OSC 3", 3, 1, &[("osc3_semitone", "Semitone"), ("osc3_tune", "Tune"), ("osc3_shape", "Shape")]),
    ]);
    row(y2, vec![
        ("MIX", 5, 1, &[("osc1_level", "Osc 1"), ("osc2_level", "Osc 2"), ("osc3_level", "Osc 3"), ("noise_level", "Noise"), ("ext_level", "Ext In (+)")]),
        ("LFO 1 / LFO 2", 4, 1, &[("lfo1_speed", "LFO1 Speed"), ("lfo1_shape", "LFO1 Shape"), ("lfo2_speed", "LFO2 Speed"), ("lfo2_delay", "LFO2 Delay")]),
        ("GLIDE / BEND", 4, 1, &[("portamento_time", "Porta Time"), ("portamento_mode", "Porta Mode"), ("pitchbend_scale", "Bend Range"), ("pitch_mod_source", "Pitch Mod Src")]),
    ]);
    row(y3, vec![
        ("ENV 1  (filter)", 6, 1, &[("env1_attack", "Attack"), ("env1_decay", "Decay"), ("env1_sustain", "Sustain"), ("env1_release", "Release"), ("env1_keytrack", "Keytrack"), ("env1_trigger", "Trigger")]),
        ("ENV 2  (amp)", 6, 1, &[("env2_attack", "Attack"), ("env2_decay", "Decay"), ("env2_sustain", "Sustain"), ("env2_release", "Release"), ("env2_keytrack", "Keytrack"), ("env2_trigger", "Trigger")]),
        ("PITCH MOD", 1, 1, &[("pitch_mod_amount", "Amount")]),
    ]);
    row(y4, vec![
        ("VCF", 7, 1, &[("cutoff", "Cutoff"), ("resonance", "Resonance"), ("cutoff_keytrack", "Keytrack"), ("cutoff_env1_sens", "Env1 Sens"), ("cutoff_velo_sens", "Velo Sens"), ("cutoff_mod_source", "Mod Source"), ("cutoff_mod_amount", "Mod Amount")]),
        ("VCA", 3, 1, &[("volume", "Volume"), ("volume_velo_sens", "Velo Sens"), ("panning", "Pan")]),
        ("CV OUT 2  (Pulse+)", 2, 1, &[("cv2_source", "Source"), ("cv2_amount", "Amount")]),
    ]);
    row(y5, vec![
        ("MOD MATRIX", 6, 2, &[
            ("mod1_source", "Mod 1 Src"), ("mod1_amount", "Amount"), ("mod1_dest", "Dest"), ("mod2_source", "Mod 2 Src"), ("mod2_amount", "Amount"), ("mod2_dest", "Dest"),
            ("mod3_source", "Mod 3 Src"), ("mod3_amount", "Amount"), ("mod3_dest", "Dest"), ("mod4_source", "Mod 4 Src"), ("mod4_amount", "Amount"), ("mod4_dest", "Dest")]),
        ("ARP", 5, 1, &[("arp_active", "Active"), ("arp_mode", "Mode"), ("arp_range", "Range"), ("arp_clock", "Clock"), ("arp_tempo", "Tempo")]),
    ]);
    v
}

fn draw(ui: &mut Ui, params: &PulseParams, shared: &Shared, setter: &ParamSetter, state: &mut GuiState) {
    header(ui, params, shared, setter, state);
    for s in sections() {
        section_frame(ui, &s);
        for (i, (id, short)) in s.items.iter().enumerate() {
            let idx = spec::PARAMS.iter().position(|p| p.id == *id).expect("param id");
            let sp = &spec::PARAMS[idx];
            let p = params.program_param(idx);
            let (col, row) = (i % s.cols, i / s.cols);
            let cx = s.rect.min.x + 8.0 + COL_W * col as f32 + COL_W / 2.0;
            let cy = s.rect.min.y + 18.0 + ROW_H * row as f32 + ROW_H / 2.0;
            match sp.kind {
                Kind::Enum | Kind::ModSource | Kind::ModDest => dropdown(ui, Pos2::new(cx, cy), short, sp, p, setter, idx),
                _ => knob(ui, Pos2::new(cx, cy), 20.0, short, p, setter),
            }
        }
    }
}

fn section_frame(ui: &mut Ui, s: &Section) {
    let p = ui.painter();
    p.rect_filled(s.rect, CornerRadius::same(6), SECTION);
    p.rect_stroke(s.rect, CornerRadius::same(6), Stroke::new(1.0, SECTION_EDGE), StrokeKind::Inside);
    p.rect_filled(Rect::from_min_size(s.rect.min + Vec2::new(8.0, 6.0), Vec2::new(3.0, 10.0)), CornerRadius::ZERO, ACCENT);
    p.text(s.rect.min + Vec2::new(16.0, 11.0), Align2::LEFT_CENTER, s.title, FontId::proportional(11.0), TEXT);
}

// ---------------------------------------------------------------------------
// Header: patch name, MIDI ports, actions
// ---------------------------------------------------------------------------

fn header(ui: &mut Ui, params: &PulseParams, shared: &Shared, setter: &ParamSetter, state: &mut GuiState) {
    let now = ui.input(|i| i.time);
    if now - state.last_scan > 3.0 {
        state.inputs = midi_io::list_inputs();
        state.outputs = midi_io::list_outputs();
        state.last_scan = now;
    }
    let rect = Rect::from_min_size(Pos2::new(14.0, 12.0), Vec2::new(WIDTH as f32 - 28.0, 68.0));
    ui.painter().rect_filled(rect, CornerRadius::same(6), SECTION);
    ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, SECTION_EDGE), StrokeKind::Inside);
    ui.painter().text(rect.min + Vec2::new(14.0, 20.0), Align2::LEFT_CENTER, "WALDORF PULSE", FontId::proportional(18.0), ACCENT);
    ui.painter().text(rect.min + Vec2::new(14.0, 44.0), Align2::LEFT_CENTER, "editor & librarian", FontId::proportional(11.0), TEXT_DIM);

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 8.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.add_space(170.0);
    child.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.colored_label(TEXT_DIM, "Patch");
            let mut name = params.patch_name.read().clone();
            if ui.add(egui::TextEdit::singleline(&mut name).desired_width(160.0)).changed() {
                *params.patch_name.write() = name;
            }
            ui.add_space(12.0);
            ui.colored_label(TEXT_DIM, "Ch");
            int_drag(ui, &params.midi_channel, setter);
            ui.colored_label(TEXT_DIM, "Dev ID");
            int_drag(ui, &params.device_id, setter);
            ui.add_space(12.0);
            let mut host = params.host_midi_out.value();
            if ui.checkbox(&mut host, "Host MIDI out").changed() {
                setter.begin_set_parameter(&params.host_midi_out);
                setter.set_parameter(&params.host_midi_out, host);
                setter.end_set_parameter(&params.host_midi_out);
            }
        });
        ui.horizontal(|ui| {
            ui.colored_label(TEXT_DIM, "To Pulse");
            port_combo(ui, "out", &state.outputs, &params.midi_out_port, |n| shared.midi.open_output(n), &mut state.status, &shared.midi);
            ui.colored_label(TEXT_DIM, "From Pulse");
            port_combo(ui, "in", &state.inputs, &params.midi_in_port, |n| shared.midi.open_input(n), &mut state.status, &shared.midi);
            ui.add_space(12.0);
            if ui.button("Send patch").on_hover_text("Program Dump → edit buffer").clicked() {
                shared.recall_pending.store(true, Ordering::Relaxed);
                state.status = "sent program dump".into();
            }
            if ui.button("Request patch").on_hover_text("ask the Pulse for its edit buffer").clicked() {
                let dev = params.device_id.value() as u8;
                let ok = shared.midi.send(&sysex::simple_request(dev, sysex::Func::ControllerDumpRequest));
                state.status = if ok { "requested controller dump".into() } else { "no MIDI output open".into() };
            }
            if ui.button("Init").clicked() {
                for i in 0..spec::NUM_PARAMS {
                    let p = params.program_param(i);
                    setter.begin_set_parameter(p);
                    setter.set_parameter(p, spec::PARAMS[i].default_raw() as i32);
                    setter.end_set_parameter(p);
                }
            }
            ui.colored_label(TEXT_DIM, &state.status);
        });
    });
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
        .width(200.0)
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

fn int_drag(ui: &mut Ui, p: &IntParam, setter: &ParamSetter) {
    let mut v = p.value();
    let (lo, hi) = match p.range() { IntRange::Linear { min, max } => (min, max), _ => (0, 127) };
    let r = ui.add(egui::DragValue::new(&mut v).range(lo..=hi).speed(0.1));
    if r.drag_started() || r.gained_focus() {
        setter.begin_set_parameter(p);
    }
    if r.changed() {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, v);
        setter.end_set_parameter(p);
    }
}

// ---------------------------------------------------------------------------
// Widgets
// ---------------------------------------------------------------------------

fn label(ui: &Ui, pos: Pos2, text: &str, size: f32, color: Color32) {
    ui.painter().text(pos, Align2::CENTER_CENTER, text, FontId::proportional(size), color);
}

fn knob(ui: &mut Ui, center: Pos2, r: f32, title: &str, p: &IntParam, setter: &ParamSetter) {
    let rect = Rect::from_center_size(center, Vec2::splat(r * 2.0 + 6.0));
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let (lo, hi) = match p.range() { IntRange::Linear { min, max } => (min, max), _ => (0, 127) };
    let span = (hi - lo) as f32;
    if resp.drag_started() {
        setter.begin_set_parameter(p);
    }
    if resp.dragged() {
        let d = resp.drag_delta();
        let fine = ui.input(|i| i.modifiers.shift);
        let step = if fine { 0.15 } else { 0.6 }; // raw units per pixel
        let v = p.value() as f32 - d.y * step + d.x * step * 0.5;
        setter.set_parameter(p, v.round().clamp(lo as f32, hi as f32) as i32);
    }
    if resp.drag_stopped() {
        setter.end_set_parameter(p);
    }
    if resp.double_clicked() {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, p.default_plain_value());
        setter.end_set_parameter(p);
    }
    let scroll = ui.input(|i| i.raw_scroll_delta.y);
    if resp.hovered() && scroll != 0.0 {
        setter.begin_set_parameter(p);
        setter.set_parameter(p, (p.value() + scroll.signum() as i32).clamp(lo, hi));
        setter.end_set_parameter(p);
    }
    let norm = (p.value() - lo) as f32 / span.max(1.0);
    let painter = ui.painter();
    painter.circle_filled(center, r, KNOB);
    painter.circle_stroke(center, r, Stroke::new(1.5, KNOB_RING));
    painter.circle_filled(center, r * 0.62, Color32::from_rgb(0x1c, 0x1c, 0x1e));
    let a0 = 0.75 * std::f32::consts::PI;
    let a1 = a0 + 1.5 * std::f32::consts::PI * norm;
    let bipolar = p.default_plain_value() == 64 && lo == 0 && hi == 127 || (lo == 16 && hi == 112);
    let (arc_from, arc_to) = if bipolar { (a0 + 0.75 * std::f32::consts::PI, a1) } else { (a0, a1) };
    let steps = 40;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = arc_from + (arc_to - arc_from) * i as f32 / steps as f32;
            center + Vec2::new(a.cos(), a.sin()) * (r + 3.0)
        })
        .collect();
    let col = if resp.hovered() || resp.dragged() { ACCENT.gamma_multiply(1.3) } else { ACCENT };
    if (arc_to - arc_from).abs() > 0.01 {
        painter.add(Shape::line(pts, Stroke::new(2.5, col)));
    }
    let tip = center + Vec2::new(a1.cos(), a1.sin()) * (r * 0.9);
    let base = center + Vec2::new(a1.cos(), a1.sin()) * (r * 0.4);
    painter.line_segment([base, tip], Stroke::new(2.5, Color32::WHITE));
    label(ui, center + Vec2::new(0.0, -r - 13.0), title, 10.0, TEXT_DIM);
    label(ui, center + Vec2::new(0.0, r + 12.0), &p.to_string(), 10.0, TEXT);
}

fn dropdown(ui: &mut Ui, center: Pos2, title: &str, sp: &ParamSpec, p: &IntParam, setter: &ParamSetter, idx: usize) {
    label(ui, center + Vec2::new(0.0, -33.0), title, 10.0, TEXT_DIM);
    let (lo, hi) = sp.raw_range();
    let rect = Rect::from_center_size(center + Vec2::new(0.0, 4.0), Vec2::new(COL_W - 8.0, 22.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let current = p.value().clamp(lo as i32, hi as i32) as u8;
    egui::ComboBox::from_id_salt(idx)
        .selected_text(egui::RichText::new(sp.display(current)).size(10.0))
        .width(rect.width())
        .show_ui(&mut child, |ui| {
            for raw in lo..=hi {
                if ui.selectable_label(raw == current, sp.display(raw)).clicked() {
                    setter.begin_set_parameter(p);
                    setter.set_parameter(p, raw as i32);
                    setter.end_set_parameter(p);
                }
            }
        });
}
