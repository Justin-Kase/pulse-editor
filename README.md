# Pulse Editor — Waldorf Pulse / Pulse+ editor & librarian (CLAP + VST3)

A DAW plugin that controls a **Waldorf Pulse / Pulse+** (1st gen, OS 2.0) hardware
synth the same way you'd use a soft synth: every panel parameter is a plugin
parameter, patch state is saved with the project and re-sent to the hardware on
load ("total recall"), and the librarian talks SysEx to the unit's 40 user slots.

Written in **Rust** with [nih-plug](https://github.com/robbert-vdh/nih-plug).
One codebase exports **CLAP** (primary) and **VST3**, plus a standalone app for
setup/testing. Same toolchain as [rc505-clap](https://github.com/Justin-Kase/rc505-clap).

Everything the plugin does is derived from the official
[Pulse User's Manual v2.0](reference/pulse_manual_v2_0_eng.pdf) — the
Control Change table (Appendix B) and the SysEx format (Appendix C). The
machine-readable version lives in [`docs/midi-implementation.md`](docs/midi-implementation.md).

> The plugin produces **no audio**. Patch the Pulse's outputs into your interface;
> this plugin only moves MIDI.

---

![Pulse Editor GUI](docs/screenshot.png)

![Librarian](docs/librarian.png)

![Setup](docs/setup.png)

## Status / roadmap

| Phase | Feature | State |
|---|---|---|
| 0 | Repo, README, MIDI implementation spec extracted from the manual | ✅ |
| 1 | Parameter model: all 68 program parameters as nih-plug params (`src/spec.rs` table), CC-out on change | ✅ |
| 1 | MIDI I/O: direct CoreMIDI/WinMM/ALSA port via `midir` (bidirectional) **or** host-routed MIDI out | ✅ |
| 1 | Pulse → plugin sync: incoming CC and Program Dump land in `hw_values` mirror, GUI pushes them into host params | ✅ |
| 2 | SysEx: Program Dump / Bulk Dump / Global / CV-Gate / Polyphony encode+decode with checksum; all dump requests (`src/sysex.rs`, unit-tested) | ✅ |
| 2 | Total Recall: on activate send Program Dump to the edit buffer (+ CCs on host out) | ✅ (hardware-untested) |
| 3 | Librarian: request bank (P.1–P.40) / single slot, send bank / slot (Program Bulk Dump, paced 120 ms), Load/Save slot ↔ editor, bank persisted with the project (`src/library.rs`) | ✅ (hardware-untested) |
| 3 | Patch files: `.syx` import (bulk or edit-buffer dumps) / export bank + edit buffer, library folder browser, patch names stored in the plugin (the Pulse has no names) | ✅ |
| 4 | GUI (egui): replica of the Pulse+ front panel — MOD SOURCES / DESTINATIONS tables, 7‑segment display, Shift / Mode / scroll keys, parameter matrix with row LEDs and white/orange (Shift) legends, six pots bound to the lit row | ✅ |
| 4 | Init patch, Compare (A/B with the last loaded/received/init patch; Shift + ▲ like the hardware), Random (unlocked sections only), per-row section locks (padlock beside each row name) | ✅ |
| 5 | Pulse+ only: External Signal Level (MIX row), CV2 Source/Amount (GLB row), CV/Gate interface parameters (Setup window, dump request/send) | ✅ (hardware-untested) |
| 5 | Global dump (startup program, master tune, Control X, MIDI channel mode, Device ID) and Polyphony/stack dump (stack size, unit position) in the Setup window; "Request everything" = All Dump; setup persisted with the project (`src/setup.rs`) | ✅ (hardware-untested) |
| 6 | Pulse 2 import: **not possible** — Waldorf never published the Pulse 2 sound-dump format (manual rev 1.0 prints none). The librarian recognises Pulse 2 / other Waldorf model IDs in a `.syx` and says so instead of importing garbage. | ⛔ |

## What the hardware exposes (and so what the plugin covers)

**Program parameters — 68 bytes, all also reachable by CC (14–63, 102–119):**

- **OSC 1 / 2 / 3** — Semitone (−48…+48), Tune (−32…+31), Shape (Pulse / Saw / Tri; OSC2 adds Cross Mod), PW (OSC1/2), OSC2 Keytrack & Sync
- **MIX** — Osc1 / Osc2 / Osc3 / Noise level; External Signal level (Pulse+)
- **LFO 1** — Speed, Shape (Sine, Tri, Saw, Pulse, S&H, Tri/Saw/Pulse synced to MIDI clock); **LFO 2** — Speed, Delay
- **ENV 1 / ENV 2** — ADSR, Keytrack (−64…+63), Trigger mode (Single 1/2, Retrigger 1/2)
- **MOD** — 4 modulation units, each Source (16) × Amount (−64…+63) × Destination (16); Pitch Mod source/amount; Portamento time/mode; Pitchbend scale (0–24)
- **VCF** — Cutoff, Keytrack, Env1 Sens, Velo Sens, Cutoff Mod source/amount, Resonance
- **VCA** — Volume, Velo Sens, Panning
- **ARP** — Active/On/Hold, Range 1–10, Clock (1/1…1/32 straight/triplet/dotted + rhythm patterns r1–r16), Tempo (ext / 48–300 BPM), Mode (Up/Down/Alt/Random/Assign ×3)

**Global parameters (SysEx only):** Startup program, Master tune 430–450 Hz, Control X CC#, MIDI channel / Omni / Arp-out variants, Device ID.
**Pulse+ CV/Gate:** channel, CV in adjust/transpose, gate in/out polarity, CV out curve/adjust/offset.

Full byte/CC tables → [`docs/midi-implementation.md`](docs/midi-implementation.md).

## Architecture

```
┌──────────────┐  nih-plug params   ┌──────────────┐   CC / SysEx    ┌─────────┐
│  DAW / host  │◄──────────────────►│ pulse-editor │◄───────────────►│  Pulse  │
│ (automation, │  state blob (patch │  (Rust)      │  midir port or  │ Pulse+  │
│  save/load)  │  + librarian)      │              │  host MIDI out  │         │
└──────────────┘                    └──────────────┘                 └─────────┘
```

- `src/spec.rs` — the 68-row parameter table (id, CC number, dump byte, range, display/parse) — single source of truth, generated from the manual's Appendix B/C.
- `src/params.rs` — one nih-plug `IntParam` per row (raw 0–127, so host automation == hardware value), plus MIDI channel / device ID / port choice / patch name / librarian bank as persisted state.
- `src/sysex.rs` — pure encode/decode for every dump type in Appendix C, with the 7‑bit checksum. Unit-tested against byte layouts from the manual.
- `src/midi_io.rs` — `midir` in/out ports selected from the GUI; optionally also mirrors CCs to the host's MIDI output.
- `src/setup.rs` — Global / CV-Gate / Polyphony device setup model + display helpers.
- `src/library.rs` — 40-slot user bank (names + data) saved with the project, `.syx` import/export, library folder scan.
- `src/gui.rs` — egui replica of the front panel + librarian window; also drains hardware→plugin values into host params (nih-plug only allows that on the GUI thread).
- `src/lib.rs` — plugin glue: CC out on change, CC/SysEx in, total recall on activate.
- `xtask` — `cargo xtask bundle pulse_editor --release` → `.clap` / `.vst3`.

**Why direct MIDI ports instead of only host routing?** Total recall needs to
transmit on project load and the editor needs to *receive* from the Pulse for
bidirectional knobs; most hosts don't give a plugin an input from an external
MIDI device. Host routing stays as an option for people who want everything in
one MIDI track (and to avoid the Windows exclusive-port problem).

## Build

[![build](https://github.com/Justin-Kase/pulse-editor/actions/workflows/build.yml/badge.svg)](https://github.com/Justin-Kase/pulse-editor/actions/workflows/build.yml) — prebuilt CLAP/VST3 bundles for macOS (universal), Windows and Linux are attached to each [release](https://github.com/Justin-Kase/pulse-editor/releases).


```sh
rustup default stable
cargo test                                   # sysex + param-table tests
cargo xtask bundle pulse_editor --release    # → target/bundled/Pulse Editor.{clap,vst3}
cargo build --release --features standalone --bin pulse-editor   # standalone app
```

macOS install:

```sh
cp -r "target/bundled/Pulse Editor.clap" ~/Library/Audio/Plug-Ins/CLAP/
cp -r "target/bundled/Pulse Editor.vst3" ~/Library/Audio/Plug-Ins/VST3/
```

## Validation

`clap-validator validate "target/bundled/Pulse Editor.clap"` — all plugin-specific
tests pass. The 4 `state-*` failures reported by clap-validator 0.4.1 also occur on
other current nih-plug (git master) plugins and are not specific to this code.

## Using the editor

The panel works like the hardware:

- Click a **row LED** or **row name** (or press **Mode**) to light a parameter level; the **six pots** then edit that row. **Shift** (latches, orange) switches the pots to the orange-lettered parameters.
- Every matrix cell is also directly editable: drag (⇧ for fine), scroll, double-click to reset; enum cells open a menu.
- **MOD SOURCES / DESTINATIONS** highlight the selected modulation slot's routing (MOD row → Select).
- The display shows the last edited value, the MIDI LED shows real in/out traffic.
- Bottom strip: patch name, **To Pulse / From Pulse** ports, **Host MIDI out**, **Send patch** (program dump → edit buffer), **Request patch** (controller dump), **Library**, **Init**.
- **Setup**: Global (startup program, master tune, Control X, MIDI channel/omni/arp-out, Device ID), CV/Gate (Pulse+) and Polyphony stack parameters, each with Request / Send; "Request everything" pulls globals + all 40 programs.
- **Init / Random / Compare / Set ref**: Init and Random skip locked rows; Compare swaps the edit buffer with the reference (last loaded, received or Init patch — or whatever you pinned with Set ref) and back; the ▲ key glows orange while comparing.
- Click the **padlock** right of a row name to lock that section.
- **Library**: 40 user slots with Load / Save / Get / Send / ✕, Request/Send bank (paced 120 ms), `.syx` import from the library folder, export bank or edit buffer.

## Hardware setup

1. Pulse MIDI In ← interface Out, Pulse MIDI Out → interface In (needed for
   bidirectional editing and bank requests). Use an interface with proper SysEx support.
2. Set the Pulse's **Device ID** (GLB) — default 0; the plugin matches it.
3. In your DAW, **filter the Pulse's MIDI input** from the track that hosts the
   plugin, or you'll create a CC loop.
4. On Windows the plugin can't share a port with the DAW: disable the Pulse ports
   in the DAW's MIDI settings if the plugin opens them directly.

## Verify on hardware (open items)

Everything below is implemented from the manual but has not yet been exercised against a real Pulse.
If you own one, run through this list and open an issue with what you see:

1. **CV/Gate dump function code** — the manual prints `$08` for both Global Dump and CV/Gate Dump; the
   plugin sends `$09` for CV/Gate requests and distinguishes incoming dumps by length. Confirm which code the
   Pulse+ actually answers to (`src/sysex.rs`).
2. **Controller (edit-buffer) dump request** — OS 2.0 feature; confirm the unit replies to `$0B $00` and
   that the 68 bytes land in the panel in the right order (watch the ENV1/ENV2 rows and the MOD 1–4 slots).
3. **Total recall timing** — on plugin activate a Program Dump is sent to the edit buffer; check the Pulse
   accepts it while the DAW is also sending CCs (if not, raise the 120 ms pacing in `gui.rs` (`pump_queue`)).
4. **Bank request/send pacing** — 40 slots at 120 ms; if slots are skipped on receive, slow it down.
5. **Enum index order** for LFO1 shape, ARP clock (`r1–r16` rhythm patterns) and MOD source/destination
   lists — taken from Appendix B's table order; make sure the panel names match what the display shows.
6. **Polyphony / stack dump** on a multi-unit stack — only encoding is tested.
7. **Pulse (non-Plus)** — Pulse+-only rows (External level, CV2 Source/Amount, CV/Gate setup) should be
   ignored by a plain Pulse; confirm it doesn't choke on them.

## Requirements

- Waldorf Pulse / Pulse+ with OS ≥ 2.0 (needed for Controller Dump and stacking)
- macOS 11+ (Universal) / Windows 10+ / Linux, CLAP or VST3 host
- Rust stable toolchain

## License

MIT. Not affiliated with Waldorf Music. The manual in `reference/` is © Waldorf
Electronics and included for reference only.
