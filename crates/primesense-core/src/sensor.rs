// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Gabriel J. Dungan (DunganSoft Technologies)
//
// Control-channel client for a PS1080 sensor. Transport independent.

use std::fmt;

use crate::protocol::{
    FIXED_PARAMS_WORDS_V3, FixedParams, HostProtocol, Mode, Opcode, ProtocolError, ProtocolVersion,
    VersionInfo,
};

/// Largest control IN buffer the protocol uses.
pub const MAX_CONTROL_PACKET: usize = 512;

/// Transport result used by the sensor client. The boxed error carries either
/// a transport failure or a [`SensorError`].
pub type TransportResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Raw control endpoint transport.
pub trait ControlTransport {
    fn control_out(&mut self, packet: &[u8]) -> TransportResult<()>;
    fn control_in(&mut self, max_len: usize) -> TransportResult<Vec<u8>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SensorError {
    Protocol(ProtocolError),
    MissingPayload {
        operation: &'static str,
        needed: usize,
        actual: usize,
    },
    FixedParamsChunkNotWordAligned(usize),
    FixedParamsTooLarge {
        expected: usize,
        actual: usize,
    },
}

impl fmt::Display for SensorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protocol(err) => err.fmt(f),
            Self::MissingPayload {
                operation,
                needed,
                actual,
            } => write!(
                f,
                "{operation} reply payload is too short: needed {needed} bytes, got {actual}"
            ),
            Self::FixedParamsChunkNotWordAligned(len) => write!(
                f,
                "fixed parameters chunk is not a multiple of 32-bit words: {len} bytes"
            ),
            Self::FixedParamsTooLarge { expected, actual } => write!(
                f,
                "fixed parameters are too large: expected {expected} bytes, got {actual}"
            ),
        }
    }
}

impl std::error::Error for SensorError {}

impl From<ProtocolError> for SensorError {
    fn from(value: ProtocolError) -> Self {
        Self::Protocol(value)
    }
}

/// PS1080 sensor client over a control transport.
pub struct Sensor<T: ControlTransport> {
    transport: T,
    protocol: HostProtocol,
    version: Option<VersionInfo>,
}

impl<T: ControlTransport> Sensor<T> {
    pub fn new(transport: T, protocol_version: ProtocolVersion) -> Self {
        Self {
            transport,
            protocol: HostProtocol::new(protocol_version),
            version: None,
        }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    pub fn protocol_version(&self) -> ProtocolVersion {
        self.protocol.version()
    }

    pub fn version_info(&self) -> Option<&VersionInfo> {
        self.version.as_ref()
    }

    fn transact(&mut self, opcode: u16, payload: &[u8]) -> TransportResult<Vec<u8>> {
        let (id, packet) = self.protocol.encode_request(opcode, payload)?;
        self.transport.control_out(&packet)?;
        let reply = self.transport.control_in(MAX_CONTROL_PACKET)?;
        Ok(self.protocol.parse_reply(opcode, id, &reply)?)
    }

    pub fn get_version(&mut self) -> TransportResult<VersionInfo> {
        let data = self.transact(Opcode::GET_VERSION, &[])?;
        let info = VersionInfo::parse(&data)?;
        self.version = Some(info);
        Ok(info)
    }

    pub fn keep_alive(&mut self) -> TransportResult<()> {
        self.transact(Opcode::KEEP_ALIVE, &[])?;
        Ok(())
    }

    pub fn get_param(&mut self, param: u16) -> TransportResult<u16> {
        let data = self.transact(Opcode::GET_PARAM, &param.to_le_bytes())?;
        if data.len() < 2 {
            return Err(SensorError::MissingPayload {
                operation: "GET_PARAM",
                needed: 2,
                actual: data.len(),
            }
            .into());
        }
        Ok(u16::from_le_bytes([data[0], data[1]]))
    }

    pub fn set_param(&mut self, param: u16, value: u16) -> TransportResult<()> {
        let mut payload = [0u8; 4];
        payload[0..2].copy_from_slice(&param.to_le_bytes());
        payload[2..4].copy_from_slice(&value.to_le_bytes());
        self.transact(Opcode::SET_PARAM, &payload)?;
        Ok(())
    }

    pub fn get_mode(&mut self) -> TransportResult<Mode> {
        let data = self.transact(Opcode::GET_MODE, &[])?;
        if data.len() < 2 {
            return Err(SensorError::MissingPayload {
                operation: "GET_MODE",
                needed: 2,
                actual: data.len(),
            }
            .into());
        }
        Ok(Mode::from_u16(u16::from_le_bytes([data[0], data[1]])))
    }

    /// Read fixed parameters in 32-bit word offset chunks until complete.
    ///
    /// The expected size follows the firmware version from [`Self::get_version`];
    /// without a version reply the V3 (42-word) layout is assumed.
    pub fn get_fixed_params(&mut self) -> TransportResult<FixedParams> {
        let expected_words = self
            .version
            .map(|info| info.firmware().fixed_params_words())
            .unwrap_or(FIXED_PARAMS_WORDS_V3);
        let expected_bytes = expected_words * 4;
        let mut data = Vec::with_capacity(expected_bytes);

        while data.len() < expected_bytes {
            let offset_words =
                u16::try_from(data.len() / 4).map_err(|_| SensorError::FixedParamsTooLarge {
                    expected: expected_bytes,
                    actual: data.len(),
                })?;
            let chunk = self.transact(Opcode::GET_FIXED_PARAMS, &offset_words.to_le_bytes())?;
            if chunk.is_empty() {
                break;
            }
            if chunk.len() % 4 != 0 {
                return Err(SensorError::FixedParamsChunkNotWordAligned(chunk.len()).into());
            }
            if data.len() + chunk.len() > expected_bytes {
                return Err(SensorError::FixedParamsTooLarge {
                    expected: expected_bytes,
                    actual: data.len() + chunk.len(),
                }
                .into());
            }
            data.extend_from_slice(&chunk);
        }

        if data.len() < expected_bytes {
            return Err(ProtocolError::TruncatedPayload {
                needed: expected_bytes,
                actual: data.len(),
            }
            .into());
        }

        Ok(FixedParams::parse(&data)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{FW_MAGIC_V26, FirmwareVersion, HOST_MAGIC_V26};
    use std::collections::VecDeque;

    #[derive(Default)]
    struct MockTransport {
        sent: Vec<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
    }

    impl MockTransport {
        fn queue(&mut self, reply: Vec<u8>) {
            self.replies.push_back(reply);
        }
    }

    impl ControlTransport for MockTransport {
        fn control_out(&mut self, packet: &[u8]) -> TransportResult<()> {
            self.sent.push(packet.to_vec());
            Ok(())
        }

        fn control_in(&mut self, _max_len: usize) -> TransportResult<Vec<u8>> {
            match self.replies.pop_front() {
                Some(reply) => Ok(reply),
                None => Err("test transport has no queued reply".into()),
            }
        }
    }

    fn make_reply(opcode: u16, id: u16, error: u16, data: &[u8]) -> Vec<u8> {
        let size_words = 1 + data.len() / 2;
        let mut out = Vec::new();
        out.extend_from_slice(&FW_MAGIC_V26.to_le_bytes());
        out.extend_from_slice(&(size_words as u16).to_le_bytes());
        out.extend_from_slice(&opcode.to_le_bytes());
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&error.to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    fn fixed_bytes(len: usize) -> Vec<u8> {
        let mut words = vec![0i32; len];
        words[0] = 1234;
        words[14] = 2;
        words[19] = 3;
        words[23] = 0.075f32.to_bits() as i32;
        words[35] = 4;
        let mut bytes = Vec::new();
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn get_version_parses_reply_and_records_it() {
        let mut version_data = vec![5, 1];
        version_data.extend_from_slice(&0x0600u16.to_le_bytes());
        version_data.extend_from_slice(&0x0020_2020u32.to_le_bytes());
        version_data.extend_from_slice(&5u16.to_le_bytes());
        version_data.extend_from_slice(&0u16.to_le_bytes());

        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::GET_VERSION, 0, 0, &version_data));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);

        let info = sensor.get_version().unwrap();
        assert_eq!(info.build, 600);
        assert_eq!(info.chip_name(), "PS1080");
        assert_eq!(
            sensor.version_info().unwrap().firmware(),
            FirmwareVersion::new(5, 1, 600)
        );
        assert_eq!(sensor.transport().sent.len(), 1);
        assert_eq!(
            &sensor.transport().sent[0][..2],
            &HOST_MAGIC_V26.to_le_bytes()
        );
    }

    #[test]
    fn keep_alive_sends_empty_payload() {
        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::KEEP_ALIVE, 0, 0, &[]));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);
        sensor.keep_alive().unwrap();
        let sent = &sensor.transport().sent[0];
        assert_eq!(sent.len(), 8);
        assert_eq!(&sent[4..6], &Opcode::KEEP_ALIVE.to_le_bytes());
    }

    #[test]
    fn get_and_set_param() {
        let mut mock = MockTransport::default();
        mock.queue(make_reply(
            Opcode::GET_PARAM,
            0,
            0,
            &0x1234u16.to_le_bytes(),
        ));
        mock.queue(make_reply(Opcode::SET_PARAM, 1, 0, &[]));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);

        assert_eq!(sensor.get_param(0x0007).unwrap(), 0x1234);
        assert_eq!(&sensor.transport().sent[0][8..10], &0x0007u16.to_le_bytes());

        sensor.set_param(0x0007, 0x0101).unwrap();
        assert_eq!(
            &sensor.transport().sent[1][8..12],
            &[0x07, 0x00, 0x01, 0x01]
        );
    }

    #[test]
    fn get_mode_maps_value_and_rejects_short_payload() {
        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::GET_MODE, 0, 0, &1u16.to_le_bytes()));
        mock.queue(make_reply(Opcode::GET_MODE, 1, 0, &[1]));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);

        assert_eq!(sensor.get_mode().unwrap(), Mode::Ps);
        let err = sensor.get_mode().unwrap_err();
        assert!(err.to_string().contains("GET_MODE"));
    }

    #[test]
    fn get_param_reports_short_payload() {
        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::GET_PARAM, 0, 0, &[]));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);
        let err = sensor.get_param(1).unwrap_err();
        assert!(err.to_string().contains("GET_PARAM"));
    }

    #[test]
    fn fixed_params_are_read_in_offset_chunks() {
        let bytes = fixed_bytes(FIXED_PARAMS_WORDS_V3);
        assert_eq!(bytes.len(), 168);
        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::GET_FIXED_PARAMS, 0, 0, &bytes[..20]));
        mock.queue(make_reply(Opcode::GET_FIXED_PARAMS, 1, 0, &bytes[20..]));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);

        let params = sensor.get_fixed_params().unwrap();
        assert_eq!(params.serial_number, 1234);
        assert_eq!(params.depth_cmos_type, 2);
        assert_eq!(params.image_cmos_type, 3);
        assert_eq!(params.d_cmos_emitter_distance, 0.075);
        assert_eq!(params.sensor_type, 4);

        assert_eq!(sensor.transport().sent.len(), 2);
        assert_eq!(&sensor.transport().sent[0][8..10], &0u16.to_le_bytes());
        assert_eq!(&sensor.transport().sent[1][8..10], &5u16.to_le_bytes());
    }

    #[test]
    fn fixed_params_use_firmware_layout_after_get_version() {
        let mut version_data = vec![1, 1];
        version_data.extend_from_slice(&17u16.to_le_bytes());
        version_data.extend_from_slice(&0x0020_2020u32.to_le_bytes());
        version_data.extend_from_slice(&0u16.to_le_bytes());
        version_data.extend_from_slice(&0u16.to_le_bytes());

        let bytes = fixed_bytes(39);
        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::GET_VERSION, 0, 0, &version_data));
        mock.queue(make_reply(Opcode::GET_FIXED_PARAMS, 1, 0, &bytes));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);

        sensor.get_version().unwrap();
        let params = sensor.get_fixed_params().unwrap();
        assert_eq!(params.serial_number, 1234);
        assert_eq!(params.use_ext_phy, 0);
    }

    #[test]
    fn fixed_params_stop_on_empty_chunk_and_report_short() {
        let bytes = fixed_bytes(FIXED_PARAMS_WORDS_V3);
        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::GET_FIXED_PARAMS, 0, 0, &bytes[..40]));
        mock.queue(make_reply(Opcode::GET_FIXED_PARAMS, 1, 0, &[]));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);
        let err = sensor.get_fixed_params().unwrap_err();
        assert!(err.to_string().contains("168"));
        assert_eq!(sensor.transport().sent.len(), 2);
    }

    #[test]
    fn fixed_params_reject_misaligned_and_oversized_chunks() {
        let bytes = fixed_bytes(FIXED_PARAMS_WORDS_V3);
        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::GET_FIXED_PARAMS, 0, 0, &bytes[..2]));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);
        let err = sensor.get_fixed_params().unwrap_err();
        assert!(err.to_string().contains("multiple of 32-bit words"));

        let mut too_big = bytes.clone();
        too_big.extend_from_slice(&[0, 0, 0, 0]);
        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::GET_FIXED_PARAMS, 0, 0, &too_big));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);
        let err = sensor.get_fixed_params().unwrap_err();
        assert!(err.to_string().contains("too large"));
    }

    #[test]
    fn protocol_nack_surfaces_as_error() {
        let mut mock = MockTransport::default();
        mock.queue(make_reply(Opcode::GET_MODE, 0, 5, &[]));
        let mut sensor = Sensor::new(mock, ProtocolVersion::V26);
        let err = sensor.get_mode().unwrap_err();
        assert!(err.to_string().contains("NACK_BAD_PARAMS"));
    }
}
