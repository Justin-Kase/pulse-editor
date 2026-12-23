//! Waldorf Pulse SysEx encode/decode (manual v2.0, Appendix C).

use crate::spec::{DUMP_FIRST, NUM_PARAMS, PROGRAM_DUMP_LEN};
use serde::{Deserialize, Serialize};

pub const SOX: u8 = 0xF0;
pub const EOX: u8 = 0xF7;
pub const WALDORF: u8 = 0x3E;
pub const PULSE: u8 = 0x0B;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Func {
    ProgramDump = 0x00,
    ProgramBulkDump = 0x01,
    GlobalDump = 0x08,
    /// Manual prints $08 here too (collides with GlobalDump); distinguished by length. TODO verify on hardware.
    CvGateDump = 0x09,
    PolyphonyDump = 0x0A,
    ProgramDumpRequest = 0x40,
    ProgramBulkDumpRequest = 0x41,
    GlobalDumpRequest = 0x48,
    CvGateDumpRequest = 0x49,
    PolyphonyDumpRequest = 0x4A,
    ControllerDumpRequest = 0x4B,
}

/// 7-bit checksum: sum of bytes, bit 7 cleared.
pub fn checksum(data: &[u8]) -> u8 {
    data.iter().fold(0u32, |a, &b| a + b as u32) as u8 & 0x7F
}

fn header(device_id: u8, func: Func) -> Vec<u8> {
    vec![SOX, WALDORF, PULSE, device_id & 0x7F, func as u8]
}

/// 68 raw parameter values in dump-byte order (bytes 6..=73).
pub type ProgramData = [u8; NUM_PARAMS];

/// Program Dump ($00) — written to the edit buffer. `program` 0..=99 (99 = P.rn).
pub fn program_dump(device_id: u8, program: u8, data: &ProgramData) -> Vec<u8> {
    build_program(device_id, Func::ProgramDump, program, data)
}

/// Program Bulk Dump ($01) — stores into user slot `program` 0..=39.
pub fn program_bulk_dump(device_id: u8, program: u8, data: &ProgramData) -> Vec<u8> {
    debug_assert!(program < 40);
    build_program(device_id, Func::ProgramBulkDump, program, data)
}

fn build_program(device_id: u8, func: Func, program: u8, data: &ProgramData) -> Vec<u8> {
    let mut m = header(device_id, func);
    m.push(program & 0x7F);
    m.extend(data.iter().map(|b| b & 0x7F));
    m.push(0); // byte 74 reserved
    let chk = checksum(&m[DUMP_FIRST..=74]);
    m.push(chk);
    m.push(EOX);
    debug_assert_eq!(m.len(), PROGRAM_DUMP_LEN);
    m
}

pub fn program_dump_request(device_id: u8, program: u8) -> Vec<u8> {
    let mut m = header(device_id, Func::ProgramDumpRequest);
    m.push(program & 0x7F);
    m.push(EOX);
    m
}

pub fn program_bulk_dump_request(device_id: u8, program: u8) -> Vec<u8> {
    let mut m = header(device_id, Func::ProgramBulkDumpRequest);
    m.push(program & 0x7F);
    m.push(EOX);
    m
}

pub fn simple_request(device_id: u8, func: Func) -> Vec<u8> {
    let mut m = header(device_id, func);
    m.push(EOX);
    m
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalParams {
    pub startup_program: u8, // 0..=99
    pub master_tune: u8,     // 54..=74 => 430..450 Hz
    pub control_x: u8,       // CC number
    pub midi_channel: u8,    // 0 omni, 1..16, 17 A.omni, 18..33 A.1..16
    pub device_id: u8,       // 0..=126
}

pub fn global_dump(device_id: u8, g: &GlobalParams) -> Vec<u8> {
    let mut m = header(device_id, Func::GlobalDump);
    m.extend([g.startup_program, g.master_tune, g.control_x, g.midi_channel, g.device_id].map(|b| b & 0x7F));
    let chk = checksum(&m[5..=9]);
    m.push(chk);
    m.push(EOX);
    m
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CvGateParams {
    pub channel: u8,        // 0 off, 1..=16
    pub cv_in_adjust: u8,   // raw, display -64
    pub cv_in_transpose: u8,// 0..=72 => -36..+36
    pub gate_in_polarity: u8,
    pub gate_out_polarity: u8,
    pub cv_out_curve: u8,
    pub cv_out_adjust: u8,
    pub cv_out_offset: u8,
}

pub fn cvgate_dump(device_id: u8, c: &CvGateParams) -> Vec<u8> {
    let mut m = header(device_id, Func::CvGateDump);
    m.extend(
        [c.channel, c.cv_in_adjust, c.cv_in_transpose, 0, c.gate_in_polarity, c.gate_out_polarity, c.cv_out_curve, c.cv_out_adjust, c.cv_out_offset, 0]
            .map(|b| b & 0x7F),
    );
    let chk = checksum(&m[5..=14]);
    m.push(chk);
    m.push(EOX);
    m
}

/// Polyphony Parameter Dump ($0A): `count_minus_one` = number of stacked Pulses − 1 (0..=11),
/// `id_minus_one` = this unit's position − 1. No checksum.
pub fn polyphony_dump(device_id: u8, count_minus_one: u8, id_minus_one: u8) -> Vec<u8> {
    let mut m = header(device_id, Func::PolyphonyDump);
    m.extend([count_minus_one & 0x7F, id_minus_one & 0x7F, EOX]);
    m
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    Program { program: u8, data: ProgramData },
    ProgramBulk { program: u8, data: ProgramData },
    Global(GlobalParams),
    CvGate(CvGateParams),
    Polyphony { count_minus_one: u8, id_minus_one: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    NotPulse,
    WrongDevice { got: u8 },
    BadLength(usize),
    BadChecksum { expected: u8, got: u8 },
    UnknownFunc(u8),
}

/// Parse a complete SysEx message from the Pulse. `device_id = None` accepts any device.
pub fn parse(msg: &[u8], device_id: Option<u8>) -> Result<Incoming, ParseError> {
    if msg.len() < 6 || msg[0] != SOX || msg[1] != WALDORF || msg[2] != PULSE || *msg.last().unwrap() != EOX {
        return Err(ParseError::NotPulse);
    }
    if let Some(d) = device_id {
        if msg[3] != d && msg[3] != 0x7F {
            return Err(ParseError::WrongDevice { got: msg[3] });
        }
    }
    match msg[4] {
        f @ (0x00 | 0x01) => {
            if msg.len() != PROGRAM_DUMP_LEN {
                return Err(ParseError::BadLength(msg.len()));
            }
            let expected = checksum(&msg[DUMP_FIRST..=74]);
            if msg[75] != expected {
                return Err(ParseError::BadChecksum { expected, got: msg[75] });
            }
            let mut data = [0u8; NUM_PARAMS];
            data.copy_from_slice(&msg[DUMP_FIRST..DUMP_FIRST + NUM_PARAMS]);
            let program = msg[5];
            Ok(if f == 0 { Incoming::Program { program, data } } else { Incoming::ProgramBulk { program, data } })
        }
        0x08 | 0x09 => match msg.len() {
            12 => {
                let expected = checksum(&msg[5..=9]);
                if msg[10] != expected {
                    return Err(ParseError::BadChecksum { expected, got: msg[10] });
                }
                Ok(Incoming::Global(GlobalParams {
                    startup_program: msg[5],
                    master_tune: msg[6],
                    control_x: msg[7],
                    midi_channel: msg[8],
                    device_id: msg[9],
                }))
            }
            17 => {
                let expected = checksum(&msg[5..=14]);
                if msg[15] != expected {
                    return Err(ParseError::BadChecksum { expected, got: msg[15] });
                }
                Ok(Incoming::CvGate(CvGateParams {
                    channel: msg[5],
                    cv_in_adjust: msg[6],
                    cv_in_transpose: msg[7],
                    gate_in_polarity: msg[9],
                    gate_out_polarity: msg[10],
                    cv_out_curve: msg[11],
                    cv_out_adjust: msg[12],
                    cv_out_offset: msg[13],
                }))
            }
            n => Err(ParseError::BadLength(n)),
        },
        0x0A => {
            if msg.len() != 8 {
                return Err(ParseError::BadLength(msg.len()));
            }
            Ok(Incoming::Polyphony { count_minus_one: msg[5], id_minus_one: msg[6] })
        }
        f => Err(ParseError::UnknownFunc(f)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ProgramData {
        let mut d = [0u8; NUM_PARAMS];
        for (i, b) in d.iter_mut().enumerate() {
            *b = ((i * 7) % 128) as u8;
        }
        d[0] = 64; // osc1 semitone in 16..112
        d
    }

    #[test]
    fn program_dump_layout() {
        let m = program_dump(0, 5, &sample());
        assert_eq!(m.len(), 77);
        assert_eq!(&m[..6], &[0xF0, 0x3E, 0x0B, 0, 0x00, 5]);
        assert_eq!(m[74], 0);
        assert_eq!(m[76], 0xF7);
        assert_eq!(m[75], checksum(&m[6..=74]));
    }

    #[test]
    fn roundtrip_program() {
        let d = sample();
        let m = program_bulk_dump(3, 12, &d);
        match parse(&m, Some(3)).unwrap() {
            Incoming::ProgramBulk { program, data } => {
                assert_eq!(program, 12);
                assert_eq!(data, d);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn checksum_detects_corruption() {
        let mut m = program_dump(0, 0, &sample());
        m[20] ^= 1;
        assert!(matches!(parse(&m, None), Err(ParseError::BadChecksum { .. })));
    }

    #[test]
    fn roundtrip_global_and_cvgate() {
        let g = GlobalParams { startup_program: 0, master_tune: 64, control_x: 11, midi_channel: 1, device_id: 0 };
        assert_eq!(parse(&global_dump(0, &g), None).unwrap(), Incoming::Global(g.clone()));
        let c = CvGateParams { channel: 1, cv_in_adjust: 64, cv_in_transpose: 36, gate_in_polarity: 0, gate_out_polarity: 2, cv_out_curve: 1, cv_out_adjust: 64, cv_out_offset: 64 };
        assert_eq!(parse(&cvgate_dump(0, &c), None).unwrap(), Incoming::CvGate(c.clone()));
    }

    #[test]
    fn polyphony_roundtrip() {
        let m = polyphony_dump(0, 3, 1);
        assert_eq!(m.len(), 8);
        assert_eq!(parse(&m, None).unwrap(), Incoming::Polyphony { count_minus_one: 3, id_minus_one: 1 });
    }

    #[test]
    fn requests() {
        assert_eq!(simple_request(0, Func::ControllerDumpRequest), vec![0xF0, 0x3E, 0x0B, 0, 0x4B, 0xF7]);
        assert_eq!(program_dump_request(2, 40), vec![0xF0, 0x3E, 0x0B, 2, 0x40, 40, 0xF7]);
    }

    #[test]
    fn rejects_other_devices() {
        let m = program_dump(4, 0, &sample());
        assert_eq!(parse(&m, Some(1)), Err(ParseError::WrongDevice { got: 4 }));
    }
}
