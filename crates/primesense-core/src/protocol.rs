// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Gabriel J. Dungan (DunganSoft Technologies)
//
// PS1080 host protocol framing, version info, modes and fixed parameters.
// Derived from the OpenNI2 PS1080 driver (Apache-2.0); see NOTICE.

use std::fmt;

pub const HOST_MAGIC_V25: u16 = 0x5053; // "PS"
pub const FW_MAGIC_V25: u16 = 0x5350; // "SP"
pub const HOST_MAGIC_V26: u16 = 0x4d47; // "MG"
pub const FW_MAGIC_V26: u16 = 0x4252; // "BR"

pub const HEADER_LEN_V25: usize = 10;
pub const HEADER_LEN_V26: usize = 8;

pub const VERSION_PAYLOAD_LEN: usize = 12;

pub const FIXED_PARAMS_WORDS_V3: usize = 42;
pub const FIXED_PARAMS_WORDS_V26: usize = 39;
pub const FIXED_PARAMS_WORDS_V20: usize = 38;

pub const CHIP_PS1000: u32 = 0x0010_1010;
pub const CHIP_PS1080: u32 = 0x0020_2020;
pub const CHIP_PS1080A6: u32 = 0x0021_2020;

/// PS1080 host protocol opcodes (base / V3+ numbering).
pub struct Opcode;

impl Opcode {
    pub const GET_VERSION: u16 = 0;
    pub const KEEP_ALIVE: u16 = 1;
    pub const GET_PARAM: u16 = 2;
    pub const SET_PARAM: u16 = 3;
    pub const GET_FIXED_PARAMS: u16 = 4;
    pub const GET_MODE: u16 = 5;
    pub const SET_MODE: u16 = 6;
    pub const GET_LOG: u16 = 7;
    pub const GET_SERIAL_NUMBER: u16 = 37;
    pub const KILL: u16 = 999;
}

/// Reply error codes.
pub fn nack_name(code: u16) -> &'static str {
    match code {
        0 => "ACK",
        1 => "NACK_UNKNOWN_ERROR",
        2 => "NACK_INVALID_COMMAND",
        3 => "NACK_BAD_PACKET_CRC",
        4 => "NACK_BAD_PACKET_SIZE",
        5 => "NACK_BAD_PARAMS",
        6 => "NACK_I2C_TRANSACTION_FAILED",
        7 => "NACK_FILE_NOT_FOUND",
        8 => "NACK_FILE_CREATE_FAILURE",
        9 => "NACK_FILE_WRITE_FAILURE",
        10 => "NACK_FILE_DELETE_FAILURE",
        11 => "NACK_FILE_READ_FAILURE",
        12 => "NACK_BAD_COMMAND_SIZE",
        13 => "NACK_NOT_READY",
        14 => "NACK_OVERFLOW",
        15 => "NACK_OVERLAY_NOT_LOADED",
        16 => "NACK_FILE_SYSTEM_LOCKED",
        _ => "NACK_UNKNOWN",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    OddPayloadLength(usize),
    PacketTooLarge(usize),
    ReplyTooShort { actual: usize, minimum: usize },
    ReplyMagicNotFound(u16),
    InvalidReplySize(u16),
    TruncatedReply { expected_end: usize, actual: usize },
    IdMismatch { expected: u16, actual: u16 },
    OpcodeMismatch { expected: u16, actual: u16 },
    Nack(u16),
    TruncatedPayload { needed: usize, actual: usize },
    InvalidFixedParamsLength(usize),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OddPayloadLength(len) => {
                write!(f, "request payload must have even length, got {len} bytes")
            }
            Self::PacketTooLarge(len) => write!(f, "packet is too large: {len} bytes"),
            Self::ReplyTooShort { actual, minimum } => {
                write!(f, "reply is too short: {actual} bytes (minimum {minimum})")
            }
            Self::ReplyMagicNotFound(magic) => {
                write!(f, "reply magic 0x{magic:04x} not found in buffer")
            }
            Self::InvalidReplySize(size) => write!(f, "reply size field is invalid: {size} words"),
            Self::TruncatedReply {
                expected_end,
                actual,
            } => write!(
                f,
                "reply is truncated: needs {expected_end} bytes, got {actual}"
            ),
            Self::IdMismatch { expected, actual } => {
                write!(f, "reply id mismatch: expected {expected}, got {actual}")
            }
            Self::OpcodeMismatch { expected, actual } => {
                write!(
                    f,
                    "reply opcode mismatch: expected {expected}, got {actual}"
                )
            }
            Self::Nack(code) => write!(f, "device replied NACK: {code} ({})", nack_name(*code)),
            Self::TruncatedPayload { needed, actual } => {
                write!(
                    f,
                    "payload is too short: needed {needed} bytes, got {actual}"
                )
            }
            Self::InvalidFixedParamsLength(words) => {
                write!(f, "fixed parameters length is invalid: {words} words")
            }
        }
    }
}

impl std::error::Error for ProtocolError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolVersion {
    V25,
    V26,
}

impl ProtocolVersion {
    pub const fn host_magic(self) -> u16 {
        match self {
            Self::V25 => HOST_MAGIC_V25,
            Self::V26 => HOST_MAGIC_V26,
        }
    }

    pub const fn fw_magic(self) -> u16 {
        match self {
            Self::V25 => FW_MAGIC_V25,
            Self::V26 => FW_MAGIC_V26,
        }
    }

    pub const fn header_len(self) -> usize {
        match self {
            Self::V25 => HEADER_LEN_V25,
            Self::V26 => HEADER_LEN_V26,
        }
    }
}

fn read_u16(buffer: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([buffer[offset], buffer[offset + 1]])
}

/// Host-side protocol state: version and request id counter.
#[derive(Debug, Clone)]
pub struct HostProtocol {
    version: ProtocolVersion,
    next_id: u16,
}

impl HostProtocol {
    pub fn new(version: ProtocolVersion) -> Self {
        Self {
            version,
            next_id: 0,
        }
    }

    pub fn version(&self) -> ProtocolVersion {
        self.version
    }

    /// Encode one request. Returns the request id and the packet bytes.
    pub fn encode_request(
        &mut self,
        opcode: u16,
        payload: &[u8],
    ) -> Result<(u16, Vec<u8>), ProtocolError> {
        if payload.len() % 2 != 0 {
            return Err(ProtocolError::OddPayloadLength(payload.len()));
        }
        let total_len = self.version.header_len() + payload.len();
        let size_words =
            u16::try_from(total_len / 2).map_err(|_| ProtocolError::PacketTooLarge(total_len))?;

        let id = self.next_id;
        let mut packet = Vec::with_capacity(total_len);
        packet.extend_from_slice(&self.version.host_magic().to_le_bytes());
        packet.extend_from_slice(&size_words.to_le_bytes());
        packet.extend_from_slice(&opcode.to_le_bytes());
        packet.extend_from_slice(&id.to_le_bytes());
        if self.version == ProtocolVersion::V25 {
            packet.extend_from_slice(&0u16.to_le_bytes());
        }
        packet.extend_from_slice(payload);

        self.next_id = self.next_id.wrapping_add(1);
        Ok((id, packet))
    }

    /// Validate a reply and return its data bytes (without the error word).
    ///
    /// The reply magic may appear at any byte offset in `buffer`.
    pub fn parse_reply(
        &self,
        expected_opcode: u16,
        expected_id: u16,
        buffer: &[u8],
    ) -> Result<Vec<u8>, ProtocolError> {
        let header_len = self.version.header_len();
        let minimum = header_len + 2;
        if buffer.len() < minimum {
            return Err(ProtocolError::ReplyTooShort {
                actual: buffer.len(),
                minimum,
            });
        }

        let fw_magic = self.version.fw_magic();
        let max_offset = buffer.len() - minimum;
        let mut offset = None;
        for candidate in 0..=max_offset {
            if read_u16(buffer, candidate) == fw_magic {
                offset = Some(candidate);
                break;
            }
        }
        let offset = offset.ok_or(ProtocolError::ReplyMagicNotFound(fw_magic))?;

        let size_words = read_u16(buffer, offset + 2);
        let opcode = read_u16(buffer, offset + 4);
        let id = read_u16(buffer, offset + 6);

        if id != expected_id {
            return Err(ProtocolError::IdMismatch {
                expected: expected_id,
                actual: id,
            });
        }
        if opcode != expected_opcode {
            return Err(ProtocolError::OpcodeMismatch {
                expected: expected_opcode,
                actual: opcode,
            });
        }

        let error = read_u16(buffer, offset + header_len);
        if error != 0 {
            return Err(ProtocolError::Nack(error));
        }
        if size_words == 0 {
            return Err(ProtocolError::InvalidReplySize(size_words));
        }

        let data_len = (size_words as usize - 1) * 2;
        let data_start = offset + header_len + 2;
        let data_end = data_start + data_len;
        if data_end > buffer.len() {
            return Err(ProtocolError::TruncatedReply {
                expected_end: data_end,
                actual: buffer.len(),
            });
        }

        Ok(buffer[data_start..data_end].to_vec())
    }
}

/// Firmware version as major.minor.build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FirmwareVersion {
    pub major: u8,
    pub minor: u8,
    pub build: u16,
}

impl FirmwareVersion {
    pub const fn new(major: u8, minor: u8, build: u16) -> Self {
        Self {
            major,
            minor,
            build,
        }
    }

    /// Number of fixed-parameter words the device returns for this firmware.
    pub const fn fixed_params_words(self) -> usize {
        if self.major >= 3 {
            FIXED_PARAMS_WORDS_V3
        } else if self.major > 1 || (self.major == 1 && self.minor >= 1) {
            FIXED_PARAMS_WORDS_V26
        } else {
            FIXED_PARAMS_WORDS_V20
        }
    }
}

impl fmt::Display for FirmwareVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.build)
    }
}

/// Reply payload of `GET_VERSION`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionInfo {
    pub major: u8,
    pub minor: u8,
    pub raw_build: u16,
    pub build: u16,
    pub chip: u32,
    pub fpga: u16,
    pub system: u16,
}

impl VersionInfo {
    pub fn parse(data: &[u8]) -> Result<Self, ProtocolError> {
        if data.len() < VERSION_PAYLOAD_LEN {
            return Err(ProtocolError::TruncatedPayload {
                needed: VERSION_PAYLOAD_LEN,
                actual: data.len(),
            });
        }
        let major = data[0];
        let minor = data[1];
        let raw_build = u16::from_le_bytes([data[2], data[3]]);
        let chip = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        let fpga = u16::from_le_bytes([data[8], data[9]]);
        let system = u16::from_le_bytes([data[10], data[11]]);

        Ok(Self {
            major,
            minor,
            raw_build,
            build: normalize_build(major, raw_build),
            chip,
            fpga,
            system,
        })
    }

    pub fn firmware(&self) -> FirmwareVersion {
        FirmwareVersion::new(self.major, self.minor, self.build)
    }

    pub fn chip_name(&self) -> &'static str {
        match self.chip {
            CHIP_PS1000 => "PS1000",
            CHIP_PS1080 => "PS1080",
            CHIP_PS1080A6 => "PS1080A6",
            _ => "unknown",
        }
    }
}

/// OpenNI2 compatibility: from major 5 on the build number arrives as hex.
fn normalize_build(major: u8, raw_build: u16) -> u16 {
    if major >= 5 {
        let hex = format!("{raw_build:x}");
        let digits: String = hex.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse::<u16>().unwrap_or(0)
    } else {
        raw_build
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Webcam,
    Ps,
    Maintenance,
    SoftReset,
    Reboot,
    Suspend,
    Resume,
    Init,
    SystemRestore,
    WaitForEnum,
    SafeMode,
    Unknown(u16),
}

impl Mode {
    pub const fn from_u16(value: u16) -> Self {
        match value {
            0 => Self::Webcam,
            1 => Self::Ps,
            2 => Self::Maintenance,
            3 => Self::SoftReset,
            4 => Self::Reboot,
            5 => Self::Suspend,
            6 => Self::Resume,
            7 => Self::Init,
            8 => Self::SystemRestore,
            9 => Self::WaitForEnum,
            10 => Self::SafeMode,
            other => Self::Unknown(other),
        }
    }

    pub const fn as_u16(self) -> u16 {
        match self {
            Self::Webcam => 0,
            Self::Ps => 1,
            Self::Maintenance => 2,
            Self::SoftReset => 3,
            Self::Reboot => 4,
            Self::Suspend => 5,
            Self::Resume => 6,
            Self::Init => 7,
            Self::SystemRestore => 8,
            Self::WaitForEnum => 9,
            Self::SafeMode => 10,
            Self::Unknown(value) => value,
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Webcam => f.write_str("Webcam"),
            Self::Ps => f.write_str("PS"),
            Self::Maintenance => f.write_str("Maintenance"),
            Self::SoftReset => f.write_str("SoftReset"),
            Self::Reboot => f.write_str("Reboot"),
            Self::Suspend => f.write_str("Suspend"),
            Self::Resume => f.write_str("Resume"),
            Self::Init => f.write_str("Init"),
            Self::SystemRestore => f.write_str("SystemRestore"),
            Self::WaitForEnum => f.write_str("WaitForEnum"),
            Self::SafeMode => f.write_str("SafeMode"),
            Self::Unknown(value) => write!(f, "Unknown({value})"),
        }
    }
}

/// Normalized fixed parameters (32-bit little-endian words).
#[derive(Debug, Clone, PartialEq)]
pub struct FixedParams {
    pub serial_number: i32,
    pub watchdog_timeout: i32,
    pub flash_type: i32,
    pub flash_size: i32,
    pub depth_cmos_type: i32,
    pub depth_cmos_i2c_address: i32,
    pub depth_cmos_i2c_bus: i32,
    pub image_cmos_type: i32,
    pub image_cmos_i2c_address: i32,
    pub image_cmos_i2c_bus: i32,
    pub ir_cmos_close_to_projector: i32,
    pub d_cmos_emitter_distance: f32,
    pub d_cmos_r_cmos_distance: f32,
    pub reference_distance: f32,
    pub reference_pixel_size: f32,
    pub sensor_type: i32,
    pub debug_mode: i32,
    pub use_ext_phy: i32,
    pub projector_protection_enabled: i32,
    pub projector_dac_output_voltage: i32,
    pub projector_dac_output_voltage2: i32,
    pub tec_emitter_delay: i32,
}

fn word_f32(words: &[i32], index: usize) -> f32 {
    f32::from_bits(words[index] as u32)
}

impl FixedParams {
    /// Parse from raw 32-bit words. Accepts the V3 (42), V2.6 (39) and V2.0
    /// (38) layouts; the shorter layouts fill the newer trailing fields with 0.
    pub fn from_words(words: &[i32]) -> Result<Self, ProtocolError> {
        let (use_ext_phy, projector_protection_enabled, dac1, dac2, tec_emitter_delay) =
            match words.len() {
                FIXED_PARAMS_WORDS_V3 => (words[37], words[38], words[39], words[40], words[41]),
                FIXED_PARAMS_WORDS_V26 => (words[38], 0, 0, 0, words[37]),
                FIXED_PARAMS_WORDS_V20 => (0, 0, 0, 0, words[37]),
                other => return Err(ProtocolError::InvalidFixedParamsLength(other)),
            };

        Ok(Self {
            serial_number: words[0],
            watchdog_timeout: words[1],
            flash_type: words[2],
            flash_size: words[3],
            depth_cmos_type: words[14],
            depth_cmos_i2c_address: words[15],
            depth_cmos_i2c_bus: words[16],
            image_cmos_type: words[19],
            image_cmos_i2c_address: words[20],
            image_cmos_i2c_bus: words[21],
            ir_cmos_close_to_projector: words[22],
            d_cmos_emitter_distance: word_f32(words, 23),
            d_cmos_r_cmos_distance: word_f32(words, 24),
            reference_distance: word_f32(words, 25),
            reference_pixel_size: word_f32(words, 26),
            sensor_type: words[35],
            debug_mode: words[36],
            use_ext_phy,
            projector_protection_enabled,
            projector_dac_output_voltage: dac1,
            projector_dac_output_voltage2: dac2,
            tec_emitter_delay,
        })
    }

    pub fn parse(data: &[u8]) -> Result<Self, ProtocolError> {
        if data.len() % 4 != 0 {
            return Err(ProtocolError::InvalidFixedParamsLength(data.len() / 2));
        }
        let words: Vec<i32> = data
            .chunks_exact(4)
            .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        Self::from_words(&words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(version: ProtocolVersion, opcode: u16, id: u16, error: u16, data: &[u8]) -> Vec<u8> {
        let size_words = 1 + data.len() / 2;
        let mut out = Vec::new();
        out.extend_from_slice(&version.fw_magic().to_le_bytes());
        out.extend_from_slice(&(size_words as u16).to_le_bytes());
        out.extend_from_slice(&opcode.to_le_bytes());
        out.extend_from_slice(&id.to_le_bytes());
        if version == ProtocolVersion::V25 {
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        out.extend_from_slice(&error.to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn encodes_v26_request() {
        let mut proto = HostProtocol::new(ProtocolVersion::V26);
        let (id, packet) = proto
            .encode_request(Opcode::GET_PARAM, &[0x12, 0x00])
            .unwrap();
        assert_eq!(id, 0);
        assert_eq!(packet.len(), 10);
        assert_eq!(&packet[0..2], &[0x47, 0x4d]); // "MG" little-endian
        assert_eq!(&packet[2..4], &[5, 0]); // (8 + 2) / 2 words
        assert_eq!(&packet[4..6], &[2, 0]);
        assert_eq!(&packet[6..8], &[0, 0]);
        assert_eq!(&packet[8..10], &[0x12, 0x00]);
    }

    #[test]
    fn encodes_v25_request_with_zero_crc() {
        let mut proto = HostProtocol::new(ProtocolVersion::V25);
        let (id, packet) = proto.encode_request(Opcode::GET_VERSION, &[]).unwrap();
        assert_eq!(id, 0);
        assert_eq!(packet.len(), 10);
        assert_eq!(&packet[0..2], &[0x53, 0x50]);
        assert_eq!(&packet[2..4], &[5, 0]);
        assert_eq!(&packet[4..6], &[0, 0]);
        assert_eq!(&packet[6..8], &[0, 0]);
        assert_eq!(&packet[8..10], &[0, 0]);
    }

    #[test]
    fn request_ids_increment_and_wrap() {
        let mut proto = HostProtocol::new(ProtocolVersion::V26);
        for expected in 0..=u16::MAX {
            let (id, _) = proto.encode_request(Opcode::KEEP_ALIVE, &[]).unwrap();
            assert_eq!(id, expected);
        }
        let (id, _) = proto.encode_request(Opcode::KEEP_ALIVE, &[]).unwrap();
        assert_eq!(id, 0);
    }

    #[test]
    fn rejects_odd_payload() {
        let mut proto = HostProtocol::new(ProtocolVersion::V26);
        let err = proto.encode_request(Opcode::GET_PARAM, &[0]).unwrap_err();
        assert_eq!(err, ProtocolError::OddPayloadLength(1));
        // The id is not consumed by a failed encode.
        let (id, _) = proto.encode_request(Opcode::GET_MODE, &[]).unwrap();
        assert_eq!(id, 0);
    }

    #[test]
    fn parses_v26_reply_with_leading_garbage() {
        let proto = HostProtocol::new(ProtocolVersion::V26);
        let mut buffer = vec![0xaa, 0xbb, 0xcc];
        buffer.extend_from_slice(&reply(
            ProtocolVersion::V26,
            Opcode::GET_VERSION,
            7,
            0,
            &[1, 2, 3, 4],
        ));
        let data = proto.parse_reply(Opcode::GET_VERSION, 7, &buffer).unwrap();
        assert_eq!(data, vec![1, 2, 3, 4]);
    }

    #[test]
    fn parses_v25_reply() {
        let proto = HostProtocol::new(ProtocolVersion::V25);
        let buffer = reply(ProtocolVersion::V25, Opcode::GET_MODE, 3, 0, &[1, 0]);
        let data = proto.parse_reply(Opcode::GET_MODE, 3, &buffer).unwrap();
        assert_eq!(data, vec![1, 0]);
    }

    #[test]
    fn reports_nack() {
        let proto = HostProtocol::new(ProtocolVersion::V26);
        let buffer = reply(ProtocolVersion::V26, Opcode::SET_PARAM, 1, 5, &[]);
        let err = proto
            .parse_reply(Opcode::SET_PARAM, 1, &buffer)
            .unwrap_err();
        assert_eq!(err, ProtocolError::Nack(5));
        assert!(err.to_string().contains("NACK_BAD_PARAMS"));
    }

    #[test]
    fn reports_id_and_opcode_mismatch() {
        let proto = HostProtocol::new(ProtocolVersion::V26);
        let buffer = reply(ProtocolVersion::V26, Opcode::GET_MODE, 2, 0, &[1, 0]);
        assert_eq!(
            proto.parse_reply(Opcode::GET_MODE, 1, &buffer).unwrap_err(),
            ProtocolError::IdMismatch {
                expected: 1,
                actual: 2
            }
        );
        assert_eq!(
            proto.parse_reply(Opcode::GET_MODE, 2, &buffer).unwrap(),
            vec![1, 0]
        );
        assert_eq!(
            proto
                .parse_reply(Opcode::GET_VERSION, 2, &buffer)
                .unwrap_err(),
            ProtocolError::OpcodeMismatch {
                expected: 0,
                actual: 5
            }
        );
    }

    #[test]
    fn reports_bad_magic_truncation_and_size() {
        let proto = HostProtocol::new(ProtocolVersion::V26);
        assert_eq!(
            proto.parse_reply(0, 0, &[0; 4]).unwrap_err(),
            ProtocolError::ReplyTooShort {
                actual: 4,
                minimum: 10
            }
        );
        assert_eq!(
            proto.parse_reply(0, 0, &[0; 12]).unwrap_err(),
            ProtocolError::ReplyMagicNotFound(FW_MAGIC_V26)
        );

        let mut short = reply(ProtocolVersion::V26, 0, 0, 0, &[1, 2, 3, 4]);
        short.truncate(short.len() - 2);
        assert_eq!(
            proto.parse_reply(0, 0, &short).unwrap_err(),
            ProtocolError::TruncatedReply {
                expected_end: 14,
                actual: 12
            }
        );

        let mut zero_size = reply(ProtocolVersion::V26, 0, 0, 0, &[]);
        zero_size[2] = 0;
        zero_size[3] = 0;
        assert_eq!(
            proto.parse_reply(0, 0, &zero_size).unwrap_err(),
            ProtocolError::InvalidReplySize(0)
        );
    }

    #[test]
    fn parses_version_and_normalizes_build() {
        let mut data = vec![5, 1];
        data.extend_from_slice(&0x0600u16.to_le_bytes());
        data.extend_from_slice(&CHIP_PS1080.to_le_bytes());
        data.extend_from_slice(&5u16.to_le_bytes());
        data.extend_from_slice(&0x0123u16.to_le_bytes());
        let info = VersionInfo::parse(&data).unwrap();
        assert_eq!(info.major, 5);
        assert_eq!(info.minor, 1);
        assert_eq!(info.raw_build, 0x0600);
        assert_eq!(info.build, 600);
        assert_eq!(info.chip, CHIP_PS1080);
        assert_eq!(info.chip_name(), "PS1080");
        assert_eq!(info.fpga, 5);
        assert_eq!(info.system, 0x0123);
        assert_eq!(info.firmware(), FirmwareVersion::new(5, 1, 600));
        assert_eq!(info.firmware().to_string(), "5.1.600");
    }

    #[test]
    fn keeps_build_for_old_major_and_names_chips() {
        let mut data = vec![1, 0];
        data.extend_from_slice(&17u16.to_le_bytes());
        data.extend_from_slice(&CHIP_PS1080A6.to_le_bytes());
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&0u16.to_le_bytes());
        let info = VersionInfo::parse(&data).unwrap();
        assert_eq!(info.build, 17);
        assert_eq!(info.chip_name(), "PS1080A6");

        data[4..8].copy_from_slice(&0xdead_beefu32.to_le_bytes());
        let info = VersionInfo::parse(&data).unwrap();
        assert_eq!(info.chip_name(), "unknown");
        assert_eq!(
            VersionInfo::parse(&data[..11]).unwrap_err(),
            ProtocolError::TruncatedPayload {
                needed: 12,
                actual: 11
            }
        );
    }

    #[test]
    fn maps_modes() {
        assert_eq!(Mode::from_u16(0), Mode::Webcam);
        assert_eq!(Mode::from_u16(1), Mode::Ps);
        assert_eq!(Mode::from_u16(10), Mode::SafeMode);
        assert_eq!(Mode::from_u16(99), Mode::Unknown(99));
        assert_eq!(Mode::Unknown(99).as_u16(), 99);
        assert_eq!(Mode::Ps.to_string(), "PS");
    }

    fn fixed_words(len: usize) -> Vec<i32> {
        let mut words = vec![0i32; len];
        words[0] = 1234;
        words[1] = 60000;
        words[2] = 7;
        words[3] = 1024;
        words[14] = 2;
        words[15] = 0x10;
        words[16] = 1;
        words[19] = 3;
        words[20] = 0x20;
        words[21] = 1;
        words[22] = 1;
        words[23] = 0.075f32.to_bits() as i32;
        words[24] = 0.05f32.to_bits() as i32;
        words[25] = 1.0f32.to_bits() as i32;
        words[26] = 0.00001f32.to_bits() as i32;
        words[35] = 4;
        words[36] = 0;
        words
    }

    #[test]
    fn parses_fixed_params_v3_layout() {
        let mut words = fixed_words(FIXED_PARAMS_WORDS_V3);
        words[37] = 1; // use_ext_phy
        words[38] = 1; // projector protection
        words[39] = 100;
        words[40] = 200;
        words[41] = 55; // tec
        let params = FixedParams::from_words(&words).unwrap();
        assert_eq!(params.serial_number, 1234);
        assert_eq!(params.watchdog_timeout, 60000);
        assert_eq!(params.flash_type, 7);
        assert_eq!(params.flash_size, 1024);
        assert_eq!(params.depth_cmos_type, 2);
        assert_eq!(params.depth_cmos_i2c_address, 0x10);
        assert_eq!(params.depth_cmos_i2c_bus, 1);
        assert_eq!(params.image_cmos_type, 3);
        assert_eq!(params.image_cmos_i2c_address, 0x20);
        assert_eq!(params.image_cmos_i2c_bus, 1);
        assert_eq!(params.ir_cmos_close_to_projector, 1);
        assert_eq!(params.d_cmos_emitter_distance, 0.075);
        assert_eq!(params.d_cmos_r_cmos_distance, 0.05);
        assert_eq!(params.reference_distance, 1.0);
        assert_eq!(params.reference_pixel_size, 0.00001);
        assert_eq!(params.sensor_type, 4);
        assert_eq!(params.debug_mode, 0);
        assert_eq!(params.use_ext_phy, 1);
        assert_eq!(params.projector_protection_enabled, 1);
        assert_eq!(params.projector_dac_output_voltage, 100);
        assert_eq!(params.projector_dac_output_voltage2, 200);
        assert_eq!(params.tec_emitter_delay, 55);
    }

    #[test]
    fn parses_fixed_params_shorter_layouts() {
        let mut words = fixed_words(FIXED_PARAMS_WORDS_V26);
        words[37] = 44; // tec
        words[38] = 1; // use_ext_phy
        let params = FixedParams::from_words(&words).unwrap();
        assert_eq!(params.serial_number, 1234);
        assert_eq!(params.tec_emitter_delay, 44);
        assert_eq!(params.use_ext_phy, 1);
        assert_eq!(params.projector_protection_enabled, 0);
        assert_eq!(params.projector_dac_output_voltage, 0);

        let mut words = fixed_words(FIXED_PARAMS_WORDS_V20);
        words[37] = 33;
        let params = FixedParams::from_words(&words).unwrap();
        assert_eq!(params.serial_number, 1234);
        assert_eq!(params.tec_emitter_delay, 33);
        assert_eq!(params.use_ext_phy, 0);

        assert_eq!(
            FixedParams::from_words(&[0i32; 10]).unwrap_err(),
            ProtocolError::InvalidFixedParamsLength(10)
        );
    }

    #[test]
    fn parses_fixed_params_bytes_and_sizes() {
        let mut words = fixed_words(FIXED_PARAMS_WORDS_V3);
        words[41] = 9;
        let mut bytes = Vec::new();
        for word in &words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        let params = FixedParams::parse(&bytes).unwrap();
        assert_eq!(params.tec_emitter_delay, 9);
        assert_eq!(
            FixedParams::parse(&bytes[..bytes.len() - 1]).unwrap_err(),
            ProtocolError::InvalidFixedParamsLength((bytes.len() - 1) / 2)
        );

        assert_eq!(
            FirmwareVersion::new(3, 0, 0).fixed_params_words(),
            FIXED_PARAMS_WORDS_V3
        );
        assert_eq!(
            FirmwareVersion::new(2, 0, 0).fixed_params_words(),
            FIXED_PARAMS_WORDS_V26
        );
        assert_eq!(
            FirmwareVersion::new(1, 1, 0).fixed_params_words(),
            FIXED_PARAMS_WORDS_V26
        );
        assert_eq!(
            FirmwareVersion::new(1, 0, 0).fixed_params_words(),
            FIXED_PARAMS_WORDS_V20
        );
    }
}
