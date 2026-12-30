// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Gabriel J. Dungan (DunganSoft Technologies)

//! Shared PS1080 sensor code.
//!
//! This crate has no operating-system dependencies. It contains the host
//! protocol, control-channel client and the data structures they return.

#![forbid(unsafe_code)]

pub mod protocol;
pub mod sensor;

pub use protocol::{
    FirmwareVersion, FixedParams, HostProtocol, Mode, Opcode, ProtocolError, ProtocolVersion,
    VersionInfo,
};
pub use sensor::{ControlTransport, Sensor, SensorError, TransportResult};
