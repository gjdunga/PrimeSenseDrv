# PrimeSenseDrv — Linux Plan (`linux` branch)

Status: draft. Date: 2026-12-30.
Author: Gabriel J. Dungan <gjdunga@gmail.com> (DunganSoft Technologies).
License: GPL-3.0-or-later (same as `main`).

This branch holds the Linux side of PrimeSenseDrv. The shared Rust protocol
core and scanner code are the same as on `main`. Only the operating-system
layer changes.

## 1. Goal

On Linux, the PrimeSense Carmine / PS1080 sensor (`1d27:0609`) is used as:

1. a **video camera** (PipeWire camera or a V4L2 loopback node),
2. a **game controller** (virtual gamepad and keyboard through Linux input),
3. a **3D scanner** (point cloud and mesh, same as Windows).

## 2. No custom kernel driver

On Linux, USB devices can be used from user space through `usbfs` (libusb).
The PS1080 bulk interface needs no kernel driver. OpenNI2 on Linux also uses
libusb in bulk mode (`UsbInterface=2`), so the same bulk path as Windows works.

| Layer | Owner | Kernel? |
|---|---|---|
| USB device access | `usbfs` + udev rule, libusb/nusb | no |
| Sensor protocol, streams, broker | this project, Rust | no |
| Virtual camera | PipeWire camera / `v4l2loopback` | optional third-party module |
| Gamepad and keyboard | `uinput` (in-kernel, no custom driver) | no |
| Scanner and mesher | this project, Rust | no |

`v4l2loopback` is an existing third-party kernel module, like ViGEmBus on
Windows. It is optional. It is not built by this project.

## 3. Device access

- udev rule (installed by the package):

  ```
  SUBSYSTEM=="usb", ATTR{idVendor}=="1d27", ATTR{idProduct}=="0609", TAG+="uaccess"
  ```

  This gives the logged-in user access without root. The USB Audio interface
  stays on the in-kernel `snd-usb-audio` driver.

- Transport crate: `nusb` (Linux backend, no libudev or libusb needed).
  Control channel and bulk alt 0 are the same as `main` §4. A `rusb`/libusb
  fallback can be added later if needed.

## 3.1 Workspace (L1)

| Crate | Contents |
|---|---|
| `primesense-core` | Host protocol (V2.5/V2.6 framing, reply validation), `GET_VERSION` parsing, modes, fixed parameters (V2.0/V2.6/V3 layouts), control-channel `Sensor` client. No OS dependency. |
| `primesense-usb` | `LinuxUsb` transport via `nusb`: `list_devices`, claim interface 0, alt setting 0, vendor control in/out. |
| `primesense-cli` | `primesense` binary: `list`, `version`, `params`, `mode`, `info`. |

CI: `.github/workflows/linux.yml` runs `cargo fmt --check`, `cargo clippy
-D warnings`, `cargo test` and a release build on `ubuntu-latest` with Rust
1.100.1 (pinned in `rust-toolchain.toml`).

Build and test on WSL2 Ubuntu:

```sh
cd /home/gjdunga/PrimeSenseDrv
cargo test --workspace
cargo run -p primesense-cli -- list
```

The udev rule is `packaging/udev/60-primesense.rules`; copy it to
`/etc/udev/rules.d/` and reload udev before running the CLI as a normal user.

## 4. Architecture

```
primesense-core     shared with main: protocol, codecs, calibration, frames.
primesense-usb      Linux backend: usbfs open, hot-plug, alt setting.
primesensed         user service (systemd --user) or system service: owns the
                    device, decodes frames, publishes to shared memory.
primesense-vcam     PipeWire camera source (preferred) and v4l2loopback writer.
primesense-input    virtual gamepad and keyboard through /dev/uinput.
primesense-scan     point cloud, registration, mesh reconstruction, export.
primesense-cli      list, info, capture, scan.
packaging           .deb / .rpm / Arch PKGBUILD, udev rule, systemd unit.
```

- **Virtual camera**: PipeWire camera node is the preferred path on modern
  desktops (works with portals and Wayland). A `v4l2loopback` node is the
  fallback for apps that only read `/dev/video*`.
- **Gamepad**: `/dev/uinput` virtual Xbox-style pad (`EV_KEY`, `EV_ABS`). No
  daemon config needed; the kernel input layer provides the device node.
- **Keyboard/mouse**: `/dev/uinput` or `XTest` fallback under X11.
- **Scanner**: same Rust scanner core as `main` (ICP, Poisson or ball-pivoting
  mesh, PLY/OBJ/STL export).

## 5. Signing and release

- Git commits and tags are signed with the same GPG key as `main`.
- Linux binaries do not need Authenticode. Release tarballs ship with SHA-256
  checksums and a GPG signature on the checksum file.
- Distribution packages are signed by the repository (or by the user's own
  key for local builds).

## 6. Milestones

- **L0 — Branch and plan** (done): `linux` branch, this document.
- **L1 — CI** (done): workspace scaffold, protocol core with unit tests,
  `nusb` backend, CLI, workflow on `ubuntu-latest` (fmt, clippy, test, build).
- **L2 — Bring-up** (in progress): udev rule and device open/read code are in
  place; the CLI reads `GET_VERSION`, `GET_FIXED_PARAMS` and `GET_MODE`.
  Hardware bring-up is pending: WSL2 has no USB device until the sensor is
  passed through (for example `usbipd-win`). Still to confirm on hardware:
  bulk alt 0 and endpoint roles (`0x81` depth, `0x82` image).
- **L3 — Streams**: compressed depth and image decoders; CLI capture.
- **L4 — Broker**: shared-memory and control socket; hot-plug; systemd user unit.
- **L5 — Virtual camera**: PipeWire source and v4l2loopback writer.
- **L6 — Input**: uinput gamepad and keyboard.
- **L7 — Scanner**: point cloud and mesh export.
- **L8 — Packaging**: .deb/.rpm/AUR, udev rule, systemd unit, installer script.

## 7. Risks and unknowns

- Bulk mode requires the firmware compressed formats (same as `main`).
- `v4l2loopback` needs kernel headers/DKMS on some distros; PipeWire avoids that
  but is not available everywhere.
- Some apps ignore PipeWire cameras and only list V4L2 devices.
- The same hardware checks as `main` M1 apply: endpoint roles, firmware
  versions, and calibration.
