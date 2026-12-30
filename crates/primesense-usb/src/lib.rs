// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Gabriel J. Dungan (DunganSoft Technologies)

//! Linux `usbfs` backend for PrimeSense PS1080 sensors, built on `nusb`.
//!
//! Only interface 0 (vendor control + bulk) is claimed. The audio interfaces
//! stay with the kernel `snd-usb-audio` driver.

#![forbid(unsafe_code)]

use std::io::{Error as IoError, ErrorKind};
use std::time::Duration;

use nusb::MaybeFuture;
use nusb::transfer::{ControlIn, ControlOut, ControlType, Recipient};
use primesense_core::{ControlTransport, ProtocolVersion, Sensor, TransportResult};

pub const VENDOR_ID: u16 = 0x1d27;
pub const PRODUCT_ID: u16 = 0x0609;

pub const INTERFACE: u8 = 0;
pub const ALT_SETTING: u8 = 0;

/// Bulk IN endpoint for depth frames (alt 0).
pub const ENDPOINT_DEPTH_IN: u8 = 0x81;
/// Bulk IN endpoint for image frames (alt 0).
pub const ENDPOINT_IMAGE_IN: u8 = 0x82;

const CONTROL_TIMEOUT: Duration = Duration::from_millis(5000);

/// Summary of a matching USB device from enumeration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSummary {
    pub bus: String,
    pub address: u8,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial: Option<String>,
}

impl DeviceSummary {
    fn from_info(info: &nusb::DeviceInfo) -> Self {
        Self {
            bus: info.bus_id().to_owned(),
            address: info.device_address(),
            manufacturer: info.manufacturer_string().map(str::to_owned),
            product: info.product_string().map(str::to_owned),
            serial: info.serial_number().map(str::to_owned),
        }
    }
}

fn is_supported(info: &nusb::DeviceInfo) -> bool {
    info.vendor_id() == VENDOR_ID && info.product_id() == PRODUCT_ID
}

/// List connected PrimeSense Carmine sensors.
pub fn list_devices() -> TransportResult<Vec<DeviceSummary>> {
    let devices = nusb::list_devices().wait()?;
    Ok(devices
        .filter(is_supported)
        .map(|info| DeviceSummary::from_info(&info))
        .collect())
}

/// Open interface 0 of the first connected sensor and select alt setting 0.
pub fn open_interface() -> TransportResult<LinuxUsb> {
    let info = nusb::list_devices()
        .wait()?
        .find(is_supported)
        .ok_or_else(|| {
            IoError::new(
                ErrorKind::NotFound,
                format!("no PrimeSense sensor found ({VENDOR_ID:04x}:{PRODUCT_ID:04x})"),
            )
        })?;

    let device = info.open().wait()?;
    let interface = device.detach_and_claim_interface(INTERFACE).wait()?;
    interface.set_alt_setting(ALT_SETTING).wait()?;
    Ok(LinuxUsb { interface })
}

/// Open a sensor client on the first connected device using `version`.
pub fn open_sensor(version: ProtocolVersion) -> TransportResult<Sensor<LinuxUsb>> {
    Ok(Sensor::new(open_interface()?, version))
}

/// Claimed USB interface 0 of a sensor.
pub struct LinuxUsb {
    interface: nusb::Interface,
}

impl LinuxUsb {
    /// Current alternate setting of the claimed interface.
    pub fn alt_setting(&self) -> u8 {
        self.interface.get_alt_setting()
    }
}

impl ControlTransport for LinuxUsb {
    fn control_out(&mut self, packet: &[u8]) -> TransportResult<()> {
        self.interface
            .control_out(
                ControlOut {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Device,
                    request: 0,
                    value: 0,
                    index: 0,
                    data: packet,
                },
                CONTROL_TIMEOUT,
            )
            .wait()?;
        Ok(())
    }

    fn control_in(&mut self, max_len: usize) -> TransportResult<Vec<u8>> {
        let length = u16::try_from(max_len)?;
        let data = self
            .interface
            .control_in(
                ControlIn {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Device,
                    request: 0,
                    value: 0,
                    index: 0,
                    length,
                },
                CONTROL_TIMEOUT,
            )
            .wait()?;
        Ok(data)
    }
}
