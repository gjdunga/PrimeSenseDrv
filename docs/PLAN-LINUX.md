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

- Transport crate: `nusb` (Linux backend) with a `rusb`/libusb fallback.
  Control channel and bulk alt 0 are the same as `main` §4.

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
- **L1 — CI**: GitHub Actions on `ubuntu-latest`: build, test, clippy, fmt.
- **L2 — Bring-up**: udev rule, open the device, read `GET_VERSION` and
  `GET_FIXED_PARAMS`, confirm bulk alt 0 and endpoint roles.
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
