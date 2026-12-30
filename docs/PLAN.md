# PrimeSenseDrv — Architecture Plan

Status: draft for review. Date: 2026-12-30.
Author: Gabriel J. Dungan <gjdunga@gmail.com> (DunganSoft Technologies).

## 1. Goal

Give the PrimeSense Carmine / PS1080 sensor family (`VID 1D27`, `PID 0600/0601/0609`)
a maintained, **user-mode** Windows 11 driver stack in Rust, so the device can be used as:

1. a **game controller** (body/gesture input mapped to keyboard, mouse, or gamepad),
2. a **video camera** (colour image visible to normal Windows apps),
3. a **3D scanner** (depth + colour exported as a point-cloud file).

The project is licensed **GPL-3.0-or-later**. It contains **no kernel-mode code**:
no `.sys` file, no driver signing by Microsoft, no DSE bypass.

## 2. What "non-kernel" means here

| Layer | Owner | Kernel? |
|---|---|---|
| USB host controller, hub | Microsoft `usbccgp.sys` | yes, Microsoft's |
| Interface 0 function driver | Microsoft **WinUSB** (`winusb.sys`) via our INF | yes, Microsoft's |
| Audio interfaces 1 & 2 | Microsoft `usbaudio.sys` (unchanged) | yes, Microsoft's |
| Sensor protocol, streams, broker | **this project**, Rust, user mode | no |
| Virtual camera | Windows 11 **Media Foundation virtual camera** API, user-mode COM DLL | no |
| Input injection | Win32 `SendInput` (default) | no |
| Scanner | this project, Rust, user mode | no |

Only interface 0 (`USB\VID_1D27&PID_0609&MI_00`) is re-bound away from the
in-box stack. The audio microphone stays on `usbaudio.sys` and keeps working.

The installation of Microsoft's WinUSB is done by an **INF + signed catalog**. That
signature is Authenticode over the catalog, not a driver binary signature (see §7).

## 3. Device facts (from the USB descriptor)

- Composite device: `bDeviceClass 0x00`, 3 interfaces, one configuration.
- **Interface 0** — vendor specific (`0xFF`), 3 alternate settings:
  - alt 0: EP `0x81` IN bulk 512 B, EP `0x82` IN bulk 512 B
  - alt 1: EP `0x81` IN iso (max 1024 B per microframe), EP `0x82` IN iso
  - alt 2: EP `0x81` IN iso 1 ms, EP `0x82` IN iso
- **Interface 1** — USB Audio Class 1 control; EP `0x83` IN interrupt 4 B / 8 ms.
- **Interface 2** — USB Audio Class 1 streaming; EP `0x84` IN iso, 2 ch 16-bit PCM,
  8–48 kHz. Works with the in-box `usbaudio.sys`.
- `MaxPower` 500 mA, bus powered, no serial number, `bcdDevice 0001`.

## 4. USB data path and protocol

### 4.1 Mode

Use interface 0 **alt 0 (bulk)**. It is a documented PS1080 mode
(`UsbInterface=2` in `PS1080.ini`) and needs no isochronous support, which
`nusb`/WinUSB do not provide. Bulk mode transmits **compressed** depth and
image formats only (`InputFormat=1` for depth and image), so the firmware-format
decoders are mandatory and not optional.

Endpoint role (`0x81` = depth, `0x82` = image) follows OpenNI2 `XnDeviceSensorIO.cpp`.
An upstream comment says the opposite; **verify against the device** in M1.

### 4.2 Transport

- Crate: **`nusb`** (pure Rust, WinUSB backend) for EP0 control, bulk IN, alt-setting.
- Fallback: direct WinUSB FFI through the `windows` crate if `nusb` lacks a call we need.
- A single process (`primesensed`) owns the device handle.

### 4.3 Command channel (EP0)

Matches `XnDeviceSensorIO.cpp` on the OpenNI2 PS1080 driver:

| Direction | `bmRequestType` | `bRequest` | `wValue` | `wIndex` | `wLength` |
|---|---|---|---|---|---|
| host → device | `0x40` | 0 | 0 | 0 | payload |
| device → host | `0xC0` | 0 | 0 | 0 | payload |

Packet layout (`XnHostProtocol`):
- Host header V25/V26: magic, size (in 16-bit units), opcode, request id, plus CRC16 for V26.
- Reply: firmware magic, request id, opcode, ACK; `data size = total size - header/2`.
- V25 magic host `0x5053` / device `0x5350`; V26 host `0x4D47` / device `0x4252`.
- Opcodes: `GET_VERSION=0`, `KEEP_ALIVE=1`, `GET_PARAM=2`, `SET_PARAM=3`,
  `GET_FIXED_PARAMS=4`, `GET_MODE=5`, `SET_MODE=6`, … `GET_SERIAL_NUMBER=37`.
- Startup: `GET_VERSION`, then `GET_FIXED_PARAMS` (calibration), `GET_PARAM`,
  `SET_MODE` to choose resolution/FPS/format, then open bulk streams.

### 4.4 Streaming

- Bulk stream packets carry the firmware magic, timestamp, and compressed frames.
- Firmware bug: the **first bytes on each endpoint are corrupt**; resync by
  scanning for the firmware magic before parsing.
- Depth decoding: PS compressed depth (`XnPSCompressedDepthProcessor`), then
  shift-to-depth LUT (`XnShiftToDepth`).
- Image decoding: PS compressed image (`XnPSCompressedImageProcessor`) / Bayer /
  unpack / JPEG variants, per firmware version and format.
- Calibration: per-device intrinsics and extrinsic from `GET_FIXED_PARAMS`
  (and the firmware calibration area) — needed for colour/depth alignment and
  for accurate point clouds.

Protocol constants are re-derived from OpenNI/OpenNI2 (Apache-2.0) and must carry
attribution in `NOTICE` and SPDX headers as required by Apache-2.0 §4.

## 5. Software architecture

```
primesense-core    crate: protocol, control channel, stream parsers, codecs,
                   calibration math, frame types. No Win32, unit-testable.
primesensed         user-session broker: owns WinUSB interface 0, decodes frames,
                   publishes latest depth/color/IR into shared memory and a
                   named pipe control API. Device hot-plug via WinUSB interface
                   notification.
primesense-vcam     Media Foundation media source COM DLL (Windows 11
                   MFCreateVirtualCamera) that reads frames from the broker.
vcam-host           small helper: registers the media source, starts/stops the
                   virtual camera via IMFVirtualCamera::Start.
primesense-input    maps gesture/body/keyboard input to SendInput (keyboard,
                   mouse, or virtual gamepad).
primesense-scan     point-cloud capture and export (PLY / OBJ / XYZRGB).
primesense-cli      command-line tool: list devices, info, capture, scan.
installer           installs the INF, registers the COM DLL, provisions a
                   published catalog and any dependency (see §6).
```

The broker decouples one device from many consumers: camera, input and scanner
can run at the same time and share a single decoded stream.

### 5.1 Virtual camera

- Windows 11 (build 22000+, target 22621+): `MFCreateVirtualCamera`,
  `IMFVirtualCamera::Start`, source ID = CLSID of the media-source COM DLL.
- The DLL registers under `HKLM` (admin) and is loaded by the Frame Server
  (`svchost.exe`, LocalService/LocalSystem), so it is installed to
  `Program Files`, not the user profile.
- No kernel driver, no WHQL. Windows 10 and DirectShow fallback are **out of scope**.

### 5.2 Game control

- Default: `SendInput` keyboard/mouse (user mode, no driver).
- True XInput requires a third-party kernel driver (e.g. ViGEmBus) — flagged as
  an open decision, not part of the core.

### 5.3 Scanner

- v1: XYZRGB point cloud export (PLY, OBJ) using calibration; registration of
  multiple views and mesh reconstruction are deferred.

## 6. Installer

One per-user or per-machine installer (e.g. MSI or NSIS):

1. Installs the WinUSB INF for interface 0 (`USB\VID_1D27&PID_0609&MI_00`).
2. Installs the broker, CLI and virtual-camera DLL into `Program Files`.
3. Registers the COM media source under `HKLM` (needs admin).
4. Installs any missing dependency (e.g. VC++ runtime if a prebuilt DLL needs it).
5. Optional: helps provision the catalog trust (see §7).

## 7. Signing, attribution, licensing

- **Source licence:** GPL-3.0-or-later (`LICENSE`).
- **Upstreams:** OpenNI / OpenNI2 are Apache-2.0 (compatible with GPLv3);
  NiVirtualCam is GPL-3.0. Its bundled kernel driver (`psdrv3.sys`) is **not**
  used. `NOTICE` records all references; no upstream code is copied in this commit.
- **Git:** commits and tags are signed with the maintainer's GPG key. Author and
  committer are Gabriel J. Dungan only. No other tool or service is credited as
  author, co-author, or compiler.
- **Driver package:** the INF + catalog must be Authenticode/attestation signed
  (not GPG). Options: Microsoft attestation via Partner Center + EV cert, a
  self-signed catalog provisioned into Trusted Root/Publisher, or test signing
  for development. This is an open decision (§10).

## 8. Milestones

- **M0 — Repo and plan** (done): licence, plan, README, signed initial commit.
- **M1 — Bring-up**: attach the device, bind WinUSB to interface 0, read
  `GET_VERSION`/`GET_FIXED_PARAMS`, confirm bulk alt 0 and endpoint roles.
- **M2 — Control channel**: full protocol crate with unit tests on captured traces.
- **M3 — Streaming**: compressed depth and image decoders, frames out of the CLI.
- **M4 — Broker**: shared-memory and named-pipe fan-out; hot-plug.
- **M5 — Virtual camera**: MF media source DLL + host, visible in Camera app.
- **M6 — Input mapping**: SendInput output from gesture/depth.
- **M7 — Scanner**: calibration, point-cloud export PLY/OBJ.
- **M8 — Installer and signing**: INF/catalog, COM registration, dependency install.

## 9. Risks and unknowns

- **No hardware attached at plan time** — M1 blocks on the device.
- Bulk mode requires the firmware's compressed formats; decoder coverage across
  firmware versions (V5.7.x, V5.9.x) must be established on real hardware.
- Endpoint role comment mismatch upstream (`0x81` vs `0x82`) — verify.
- `nusb`/WinUSB has no isochronous path; if bulk proves unusable the fallback
  needs an in-box or user-mode iso strategy (e.g. `usbaudio`-style path or a
  third-party library), which may conflict with "non-kernel".
- Catalog trust for the WinUSB INF on retail Windows 11 needs the chosen
  signing route before non-developer users can install.
- Virtual camera API needs Windows 11 22H2+.

## 10. Decisions needed

1. **Catalog signing route**: Microsoft attestation + EV cert vs self-signed
   catalog vs test signing only for the first releases.
2. **Gamepad backend**: `SendInput` only, or optional ViGEmBus (kernel driver).
3. **Windows 11-only** virtual camera (no Windows 10 / DirectShow fallback) — confirm.
4. **GPG key**: confirm `EAC0A2AE65CC6C9762DD6AF06877843761D5C6E6` for signing.
5. **Scanner scope**: XYZRGB export only in v1, or mesh reconstruction included.
6. **Licence and upstream notice**: confirm GPL-3.0-or-later and the NOTICE entries.
