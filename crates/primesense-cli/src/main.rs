// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Gabriel J. Dungan (DunganSoft Technologies)

//! `primesense` command-line bring-up tool for PS1080 sensors on Linux.

use std::env;
use std::process::ExitCode;

use primesense_core::{FixedParams, ProtocolVersion, TransportResult, VersionInfo};
use primesense_usb::{list_devices, open_sensor};

const USAGE: &str = "\
primesense — PS1080 bring-up tool

USAGE:
    primesense <COMMAND>

COMMANDS:
    list       List connected PrimeSense sensors
    version    Read firmware and hardware versions
    params     Read fixed parameters (geometry, CMOS, clocks)
    mode       Read the current device mode
    info       Read versions, mode and fixed parameters
    help       Show this help
";

fn print_version(info: &VersionInfo) {
    println!(
        "Firmware: {}.{}.{} (raw build 0x{:04x})",
        info.major, info.minor, info.build, info.raw_build
    );
    println!("Chip: {} (0x{:08x})", info.chip_name(), info.chip);
    println!("FPGA: 0x{:04x}", info.fpga);
    println!("System: 0x{:04x}", info.system);
}

fn print_params(params: &FixedParams) {
    println!("Serial number: {}", params.serial_number);
    println!("Watchdog timeout: {}", params.watchdog_timeout);
    println!("Flash type: {}", params.flash_type);
    println!("Flash size: {}", params.flash_size);
    println!("Depth CMOS type: {}", params.depth_cmos_type);
    println!(
        "Depth CMOS I2C: bus {}, address 0x{:02x}",
        params.depth_cmos_i2c_bus, params.depth_cmos_i2c_address
    );
    println!("Image CMOS type: {}", params.image_cmos_type);
    println!(
        "Image CMOS I2C: bus {}, address 0x{:02x}",
        params.image_cmos_i2c_bus, params.image_cmos_i2c_address
    );
    println!(
        "IR CMOS close to projector: {}",
        params.ir_cmos_close_to_projector
    );
    println!(
        "D-CMOS emitter distance: {:.6}",
        params.d_cmos_emitter_distance
    );
    println!(
        "D-CMOS/R-CMOS distance: {:.6}",
        params.d_cmos_r_cmos_distance
    );
    println!("Reference distance: {:.6}", params.reference_distance);
    println!("Reference pixel size: {:.8}", params.reference_pixel_size);
    println!("Sensor type: {}", params.sensor_type);
    println!("Debug mode: {}", params.debug_mode);
    println!("Use external PHY: {}", params.use_ext_phy);
    println!(
        "Projector protection enabled: {}",
        params.projector_protection_enabled
    );
    println!(
        "Projector DAC voltage: {} / {}",
        params.projector_dac_output_voltage, params.projector_dac_output_voltage2
    );
    println!("TEC emitter delay: {}", params.tec_emitter_delay);
}

fn cmd_list() -> TransportResult<()> {
    let devices = list_devices()?;
    if devices.is_empty() {
        println!("No PrimeSense sensors found.");
        return Ok(());
    }
    for dev in devices {
        println!(
            "bus {} address {}  manufacturer: {}  product: {}  serial: {}",
            dev.bus,
            dev.address,
            dev.manufacturer.as_deref().unwrap_or("?"),
            dev.product.as_deref().unwrap_or("?"),
            dev.serial.as_deref().unwrap_or("?"),
        );
    }
    Ok(())
}

fn run() -> TransportResult<()> {
    let Some(command) = env::args().nth(1) else {
        print!("{USAGE}");
        return Ok(());
    };

    match command.as_str() {
        "help" | "-h" | "--help" => {
            print!("{USAGE}");
            Ok(())
        }
        "list" => cmd_list(),
        "version" => {
            let mut sensor = open_sensor(ProtocolVersion::V26)?;
            let info = sensor.get_version()?;
            print_version(&info);
            Ok(())
        }
        "params" => {
            let mut sensor = open_sensor(ProtocolVersion::V26)?;
            sensor.get_version()?;
            let params = sensor.get_fixed_params()?;
            print_params(&params);
            Ok(())
        }
        "mode" => {
            let mut sensor = open_sensor(ProtocolVersion::V26)?;
            println!("Mode: {}", sensor.get_mode()?);
            Ok(())
        }
        "info" => {
            let mut sensor = open_sensor(ProtocolVersion::V26)?;
            let info = sensor.get_version()?;
            print_version(&info);
            println!("Mode: {}", sensor.get_mode()?);
            print_params(&sensor.get_fixed_params()?);
            Ok(())
        }
        other => Err(format!("unknown command: {other}\n\n{USAGE}").into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
