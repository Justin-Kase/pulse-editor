# Waldorf Pulse / Pulse+ MIDI implementation (from User's Manual v2.0, Appendix B–D)

Source: `reference/pulse_manual_v2_0_eng.pdf`, pp. 58–69, 74. `+` = Pulse+ only.

## 1. Program parameters — CC number and Program Dump byte offset

Dump offset is the byte index inside a Program Dump / Program Bulk Dump
(byte 6 = first parameter). Raw transmitted range is always 0…127 (7-bit);
"Display" is how the panel shows it. Bipolar values are stored offset by 64
(`display = raw − 64`); Semitone is `display = raw − 64` over raw 16…112.

| CC | Dump byte | Parameter | Raw range | Display |
|---:|---:|---|---|---|
| 32 | 6 | Osc1 Semitone | 16…112 | −48…+48 |
| 33 | 7 | Osc1 Tune | 0…127 | −32…+31 |
| 34 | 8 | Osc1 Shape | 0…2 | 0 Pulse, 1 Sawtooth, 2 Triangle |
| 35 | 9 | Osc1 PW | 0…127 | 0=1 %, 64=25 %, 127=50 % |
| 36 | 10 | Osc2 Semitone | 16…112 | −48…+48 |
| 37 | 11 | Osc2 Tune | 0…127 | −32…+31 |
| 38 | 12 | Osc2 Shape | 0…3 | 0 Pulse, 1 Sawtooth, 2 Triangle, 3 Cross Modulation |
| 39 | 13 | Osc2 PW | 0…127 | 0=1 %, 64=25 %, 127=50 % |
| 40 | 14 | Osc2 Keytrack | 0…1 | off / on |
| 41 | 15 | Osc2 Sync | 0…1 | off / on |
| 42 | 16 | Osc3 Semitone | 16…112 | −48…+48 |
| 43 | 17 | Osc3 Tune | 0…127 | −32…+31 |
| 44 | 18 | Osc3 Shape | 0…2 | 0 Pulse, 1 Sawtooth, 2 Triangle |
| 45 | 19 | Osc1 Level | 0…127 | 0…127 |
| 46 | 20 | Osc2 Level | 0…127 | 0…127 |
| 47 | 21 | Osc3 Level | 0…127 | 0…127 |
| 48 | 22 | Noise Level | 0…127 | 0…127 |
| 24 | 23 | LFO1 Speed | 0…127 | 0…127 |
| 25 | 24 | LFO1 Shape | 0…7 | 0 Sine, 1 Triangle, 2 Sawtooth, 3 Pulse, 4 S&H, 5 Triangle Sync, 6 Sawtooth Sync, 7 Pulse Sync |
| 26 | 25 | LFO2 Speed | 0…127 | 0…127 |
| 27 | 26 | LFO2 Delay | 0…127 | 0…127 |
| 14 | 27 | Env1 Attack | 0…127 | 0…127 |
| 15 | 28 | Env1 Decay | 0…127 | 0…127 |
| 16 | 29 | Env1 Sustain | 0…127 | 0…127 |
| 17 | 30 | Env1 Release | 0…127 | 0…127 |
| 28 | 31 | Env1 Keytrack | 0…127 | −64…+63 |
| 29 | 32 | Env1 Trigger | 0…3 | 0 Single-Trigger 1, 1 Single-Trigger 2, 2 Retrigger 1, 3 Retrigger 2 |
| 18 | 33 | Env2 Attack | 0…127 | 0…127 |
| 19 | 34 | Env2 Decay | 0…127 | 0…127 |
| 20 | 35 | Env2 Sustain | 0…127 | 0…127 |
| 21 | 36 | Env2 Release | 0…127 | 0…127 |
| 30 | 37 | Env2 Keytrack | 0…127 | −64…+63 |
| 31 | 38 | Env2 Trigger | 0…3 | as Env1 |
| 61 | 39 | Pitch Mod Amount | 0…127 | −64…+63 |
| 60 | 40 | Pitch Mod Source | 0…15 | source table |
| 5 | 41 | Portamento Time | 0…127 | 0…127 |
| 62 | 42 | Portamento Mode | 0…1 | 0 normal, 1 legato |
| 63 | 43 | Pitchbend Scale | 0…24 | 0…24 semitones |
| 108 | 44 | Mod Unit 1 Source | 0…15 | source table |
| 109 | 45 | Mod Unit 1 Amount | 0…127 | −64…+63 |
| 110 | 46 | Mod Unit 1 Destination | 0…15 | destination table |
| 111 | 47 | Mod Unit 2 Source | 0…15 | source table |
| 112 | 48 | Mod Unit 2 Amount | 0…127 | −64…+63 |
| 113 | 49 | Mod Unit 2 Destination | 0…15 | destination table |
| 114 | 50 | Mod Unit 3 Source | 0…15 | source table |
| 115 | 51 | Mod Unit 3 Amount | 0…127 | −64…+63 |
| 116 | 52 | Mod Unit 3 Destination | 0…15 | destination table |
| 117 | 53 | Mod Unit 4 Source | 0…15 | source table |
| 118 | 54 | Mod Unit 4 Amount | 0…127 | −64…+63 |
| 119 | 55 | Mod Unit 4 Destination | 0…15 | destination table |
| 102 | 56 | Arpeggiator Active | 0…2 | 0 off, 1 on, 2 Hold |
| 103 | 57 | Arpeggiator Range | 0…9 | 1…10 octaves |
| 104 | 58 | Arpeggiator Clock | 0…31 | 1/1…1/32 straight / triplet / dotted, plus rhythm patterns r1…r16 (exact index order not tabulated in the manual — verify against hardware) |
| 105 | 59 | Arpeggiator Tempo | 0…127 | 0 external (MIDI clock), 1…127 = 48…300 BPM |
| 106 | 60 | Arpeggiator Mode | 0…6 | 0 up, 1 down, 2 alternating, 3 random, 4 Assign up, 5 Assign down, 6 Assign alternating |
| 50 | 61 | Cutoff Frequency | 0…127 | 0…127 |
| 51 | 62 | Cutoff Keytrack | 0…127 | −64…+63 |
| 52 | 63 | Cutoff Env1 Sens | 0…127 | −64…+63 |
| 53 | 64 | Cutoff Velo Sens | 0…127 | −64…+63 |
| 54 | 65 | Cutoff Mod Source | 0…15 | source table |
| 55 | 66 | Cutoff Mod Amount | 0…127 | −64…+63 |
| 56 | 67 | Resonance | 0…127 | 0…127 |
| 57 | 68 | Volume | 0…127 | 0…127 |
| 58 | 69 | Volume Velo Sens | 0…127 | −64…+63 |
| 10 | 70 | Panning | 0…127 | L64…R63 |
| 49 | 71 | External Signal Level `+` | 0…127 | 0…127 |
| 22 | 72 | CV 2 Source `+` | 0…15 | source table |
| 23 | 73 | CV 2 Amount `+` | 0…127 | −64…+63 |
| — | 74 | reserved | 0 | |

Other recognised CCs (not program data): 1 Mod Wheel, 2 Breath Control,
7 Main Volume, 64 Sustain, 121 Reset All Controllers, 123 All Notes Off.
Control X (global) makes any CC 0…127 a modulation source.

### Modulation sources (0…15)

| # | Source | # | Source |
|---:|---|---:|---|
| 0 | off | 8 | Velocity |
| 1 | LFO1 | 9 | Keytrack |
| 2 | LFO1 × Modwheel | 10 | Pitch Follow |
| 3 | LFO1 × Aftertouch | 11 | Pitchbend |
| 4 | LFO2 | 12 | Modwheel |
| 5 | LFO2 × Env1 | 13 | Aftertouch |
| 6 | Envelope 1 | 14 | Breath Control |
| 7 | Envelope 2 | 15 | Control X |

### Modulation destinations (0…15)

| # | Destination | # | Destination |
|---:|---|---:|---|
| 0 | Pitch | 8 | Osc3 Level |
| 1 | Osc1 Pitch | 9 | Noise Level |
| 2 | Osc2 Pitch | 10 | Cutoff |
| 3 | Osc3 Pitch | 11 | Resonance |
| 4 | Pulsewidth 1 | 12 | Volume |
| 5 | Pulsewidth 2 | 13 | Panning |
| 6 | Osc1 Level | 14 | LFO1 Speed |
| 7 | Osc2 Level | 15 | Mod1 Amount |

## 2. SysEx

Common header: `F0 3E 0B <dev> <func> …  F7`
`3E` = Waldorf, `0B` = Pulse model ID, `dev` = Device ID 0…126 (global parameter).

**Checksum:** sum of the covered data bytes, bit 7 cleared (`sum & 0x7F`).

| Func | Message | Direction | Payload |
|---:|---|---|---|
| `00` | Program Dump | both | byte 5 = program no. 0…99 (P.1…P.99, 99 = P.rn random/edit), bytes 6…74 = parameters (table above), byte 75 = checksum over 6…74, byte 76 = F7. Total 77 bytes. Sending to the Pulse writes the **edit buffer** (temp). |
| `01` | Program Bulk Dump | both | identical layout, byte 5 = 0…39 only (user slots P.1…P.40). Sending **stores** to that user slot. |
| `08` | Global Parameter Dump | both | 5 Startup Program 0…99 · 6 Master Tune 54…74 (=430…450 Hz) · 7 Control X CC# 0…127 · 8 MIDI Channel (0 omni, 1…16, 17 A.omni, 18…33 A.1…A.16 — "A." variants also send Arp notes/clock on MIDI Out) · 9 Device ID 0…126 · 10 checksum over 5…9 · 11 F7 |
| `08`* | CV/Gate Parameter Dump `+` | both | 5 CV/Gate Channel 0 off/1…16 · 6 CV In Adjust (−64…+63) · 7 CV In Transpose 0…72 (−36…+36) · 8 reserved · 9 Gate In Polarity 0 up/1 down · 10 Gate Out Polarity 0 5L/1 12L/2 5H/3 12H · 11 CV Out Curve 0 log/1 lin · 12 CV Out Adjust · 13 CV Out Offset · 14 reserved · 15 checksum over 5…14 · 16 F7 |
| `0A` | Polyphony Parameter Dump | both | 5 number of Pulses −1 (0…11) · 6 this unit's ID −1 (0…11) · 7 F7 (no checksum) |
| `40` | Program Dump Request | → Pulse | 5 program no. 0…99 · 6 F7 |
| `41` | Program Bulk Dump Request | → Pulse | 5 program no. 0…99 · 6 F7 |
| `48` | Global Dump Request | → Pulse | 5 F7 |
| `49` | CV/Gate Dump Request `+` | → Pulse | 5 F7 |
| `4A` | Polyphony Dump Request | → Pulse | 5 F7 |
| `4B` | Controller Dump Request | → Pulse | 5 F7 — Pulse replies with every program parameter as CC messages (editor pre-init) |

\* The manual prints `$08` for the CV/Gate dump too, which collides with the
Global dump. The two are distinguishable by length (12 vs 17 bytes); the real
function code should be confirmed by capturing an "All Dump" from a Pulse+
(likely `$09`). Treat as **TODO: verify on hardware**.

### Front-panel dump types (Shift+Dump)

Program, All Programs (bulk 1–40), Global, CV/Gate (`+`), Polyphony,
Controller Dump, All Dump (global → polyphony → CV/Gate → every program as bulk).

## 3. Memory map

- Programs 1…40: user, writable (Bulk Dump / Store)
- Programs 41…99: factory, read-only (can be dumped, not written)
- P.rn: random program (program change 100 / program no. 99 in SysEx)
- The Pulse stores **no patch names**; names and categories live in the plugin/library only.

## 4. Implementation chart highlights (v1.37)

- Receives: notes 0–120 (Osc3 to 108), channel aftertouch, pitch bend, CC 1/2/5/7/10/14–63/64/102–119, program change 1–100, SysEx, song position, clock, start/stop/continue, all notes off, active sense.
- Transmits: CC 5/10/14–63/102–119 (panel edits + controller dump), SysEx, clock + start/stop (when Arp is master, "A." channel modes).
- Mode 4 (Omni off, mono) is the normal mode; Omni on is selectable.
