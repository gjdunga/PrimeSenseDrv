# PrimeSenseDrv — Architecture Plan

Status: draft for review (revision 2). Date: 2026-12-30.
Author: Gabriel J. Dungan <gjdunga@gmail.com> (DunganSoft Technologies).

## 1. Goal

Give the PrimeSense Carmine / PS1080 sensor family (`VID 1D27`, `PID 0600/0601/0609`)
a maintained Windows 10 and Windows 11 driver stack and toolkit, in Rust, so the
device can be used as:

1. a **game controller** (body/gesture input mapped to keyboard, mouse, or a
   virtual Xbox 360 gamepad through ViGEmBus),
2. a **video camera** (colour image visible to normal Windows apps, Windows 11
   native virtual camera and a Windows 10 fallback),
3. a **3D scanner** (depth + colour exported as a point-cloud file, with mesh
   reconstruction).

The project is licensed **GPL-3.0-or-later**. We prefer user-mode: WinUSB for the
USB interface and UMDF for any device driver. A kernel-mode driver is written
only when a required feature cannot be done in user mode, and must be signed.

## 2. What "non-kernel first" means here

| Layer | Owner | Kernel? |
|---|---|---|
| USB host controller, hub | Microsoft `usbccgp.sys` | yes, Microsoft |
| Interface 0 function driver | Microsoft **WinUSB** (`winusb.sys`) via our INF | yes, Microsoft |
| Audio interfaces 1 & 2 | Microsoft `usbaudio.sys` (unchanged) | yes, Microsoft |
| Sensor protocol, streams, broker | **this project**, Rust, user mode | no |
| Virtual camera (Win11) | Media Foundation virtual camera API, user-mode COM DLL | no |
| Virtual camera (Win10) | DirectShow source filter, user-mode COM DLL | no |
| Input injection | Win32 `SendInput` (default) | no |
| Virtual gamepad | **ViGEmBus** (third-party, signed) + ViGEmClient | yes, third-party |
| Scanner and mesher | this project, Rust, user mode | no |

Policy: user-mode (WinUSB, UMDF, Media Foundation, DirectShow) first. If a
kernel driver of our own is needed, it must be UMDF or KMDF, signed, and agreed
as a separate decision. The only kernel driver in the default design is
ViGEmBus, which is an existing signed third-party driver and is not built by us.

Only interface 0 (`USB\VID_1D27&PID_0609&MI_00`) is re-bound. The audio
microphone stays on `usbaudio.sys` on both Windows 10 and Windows 11.

## 3. Device facts (from the USB descriptor)

- Composite device: `bDeviceClass 0x00`, 3 interfaces, one configuration.
- **Interface 0** — vendor specific (`0xFF`), 3 alternate settings:
  - alt 0: EP `0x81` IN bulk 512 B, EP `0x82` IN bulk 512 B
  - alt 1: EP `0x81` IN iso (max 1024 B per microframe), EP `0x82` IN iso
  - alt 2: EP `0x81` IN iso 1 ms, EP `0x82` IN iso
- **Interface 1** — USB Audio Class 1 control; EP `0x83` IN interrupt 4 B / 8 ms.
- **Interface 2** — USB Audio Class 1 streaming; EP `0x84` IN iso, 2 ch 16-bit PCM,
  8–48 kHz.
- `MaxPower` 500 mA, bus powered, no serial number, `bcdDevice 0001`.
- Attached on 2026-12-30: composite device OK; `MI_00` in Error (no driver bound);
  `MI_01` on `usbaudio.sys` OK. M1 can start.

## 4. USB data path and protocol

### 4.1 Mode

Use interface 0 **alt 0 (bulk)**. It is a documented PS1080 mode
(`UsbInterface=2` in `PS1080.ini`) and needs no isochronous support, which
`nusb`/WinUSB do not provide. Bulk mode transmits **compressed** depth and
image formats only (`InputFormat=1` for depth and image), so the firmware
decoders are mandatory.

Endpoint role (`0x81` = depth, `0x82` = image) follows OpenNI2 `XnDeviceSensorIO.cpp`.
An upstream comment says the opposite; **verify against the device** in M1.

### 4.2 Transport

- Crate: **`nusb`** (pure Rust, WinUSB backend) for EP0 control, bulk IN, alt-setting.
- Fallback: direct WinUSB FFI through the `windows` crate.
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

- Bulk packets carry firmware magic, timestamp, and compressed frames.
- Firmware bug: the **first bytes on each endpoint are corrupt**; resync by
  scanning for the firmware magic.
- Depth: PS compressed depth (`XnPSCompressedDepthProcessor`), then
  shift-to-depth LUT (`XnShiftToDepth`).
- Image: PS compressed image (`XnPSCompressedImageProcessor`) / Bayer /
  unpack / JPEG variants, per firmware version and format.
- Calibration: per-device intrinsics and extrinsic from `GET_FIXED_PARAMS`
  — needed for colour/depth alignment and for accurate point clouds.

Protocol constants are re-derived from OpenNI/OpenNI2 (Apache-2.0) and carry
attribution in `NOTICE` and SPDX headers as required by Apache-2.0 §4.

## 5. Software architecture

```
primesense-core    crate: protocol, control channel, stream parsers, codecs,
                   calibration math, frame types. No Win32, unit-testable.
primesense-usb     Windows backend: nusb/WinUSB device open, hot-plug, alt
                   setting, raw transfers. Trait boundary for tests.
primesensed         user-session broker: owns interface 0, decodes frames,
                   publishes latest depth/color/IR into shared memory and a
                   named pipe control API.
primesense-vcam     Windows 11 Media Foundation virtual camera COM DLL.
primesense-vcam-ds  Windows 10 DirectShow source filter COM DLL (fallback).
vcam-host           helper: registers the media source, starts/stops the
                   virtual camera via IMFVirtualCamera::Start.
primesense-input    maps gesture/body/keyboard input to SendInput and to the
                   ViGEmBus virtual Xbox 360 gamepad.
primesense-scan     point-cloud capture, registration, surface reconstruction,
                   export (PLY / OBJ / STL / XYZRGB).
primesense-cli      command-line tool: list devices, info, capture, scan.
installer           installs INF, registers COM DLLs, installs ViGEmBus and any
                   other dependency, provisions trust (see §6).
```

The broker decouples one device from many consumers: camera, input and scanner
can run at the same time and share a single decoded stream.

### 5.1 Virtual camera

- **Windows 11 (build 22000+, target 22621+)**: `MFCreateVirtualCamera`,
  `IMFVirtualCamera::Start`, source ID = CLSID of the media-source COM DLL.
  Loaded by the Frame Server (`svchost.exe`), so the DLL lives in `Program Files`.
- **Windows 10 fallback**: DirectShow source filter (CLSID registered, category
  `CLSID_VideoInputDeviceCategory`). Visible to DirectShow apps; not a Media
  Foundation camera, so UWP Camera app does not list it. This is a documented
  limit of the fallback, not a bug.
- Both read frames from the broker by shared memory; no kernel driver, no WHQL.

### 5.2 Game control

- **Gamepad**: ViGEmBus virtual Xbox 360 controller, through the ViGEmClient
  user-mode library (or its protocol directly). ViGEmBus is installed by the
  installer if missing; it is a signed third-party driver, not built here.
- **Keyboard/mouse**: `SendInput` (user mode, no driver), for games that take
  keyboard input.
- Input mapping is configurable: gestures/depth regions → keys, mouse, or pad
  axes/buttons.

### 5.3 Scanner and mesh reconstruction

- Capture synchronised depth + colour frames.
- Point cloud: unproject with calibration → XYZRGB.
- Multiple views: registration (ICP) to align scans.
- Surface reconstruction: Poisson or ball-pivoting meshing → triangle mesh
  with vertex colour.
- Export: PLY, OBJ, STL, XYZRGB.
- v1 includes meshing; multi-view capture can be added after single-view
  meshing in the same milestone group.

## 6. Installer

One installer (e.g. MSI or NSIS), Windows 10 and Windows 11:

1. Installs the WinUSB INF for interface 0 (`USB\VID_1D27&PID_0609&MI_00`).
2. Installs the broker, CLI, and the Win11 media-source DLL and Win10
   DirectShow filter into `Program Files`.
3. Registers the COM servers (under `HKLM`, needs admin).
4. Installs **ViGEmBus** if not present (silent install of the signed
   Nefarius package), and any other dependency.
5. Handles the INF catalog trust route chosen in §7.

Development-only path for now: `installer/TestSign-Install.*` creates a per-user
test certificate, signs `primesense.cat`, turns on test signing, reboots, then
installs the INF. `installer/TestSign-Uninstall.*` removes all of it. See
`docs/TEST-SIGNING.md`.

## 7. Signing, attribution, licensing

- **Source licence:** GPL-3.0-or-later (`LICENSE`) — confirmed.
- **Upstreams:** OpenNI / OpenNI2 are Apache-2.0 (compatible with GPLv3);
  NiVirtualCam is GPL-3.0; its bundled kernel driver (`psdrv3.sys`) is **not**
  used. `NOTICE` records all references — confirmed.
- **Git:** commits and tags are signed with the maintainer's GPG key
  `EAC0A2AE65CC6C9762DD6AF06877843761D5C6E6` (ends in **C6E6**) — confirmed.
  Author and committer are Gabriel J. Dungan only. No other tool or service is
  credited as author, co-author, or compiler.
- **Code and driver signing:** apply to **OSSign** (https://ossign.org).
  See `docs/SIGNING.md` for the criteria and how the project will meet them.
- **Development signing:** local test signing (`installer/TestSign-Install.*`,
  `docs/TEST-SIGNING.md`) until OSSign approves the project.
- **Linux:** a `linux` branch holds the Linux plan (`docs/PLAN-LINUX.md`).

## 8. Milestones

- **M0 — Repo and plan** (done): licence, plan, README, signed initial commit.
- **M0.5 — Public CI**: GitHub Actions build + test + clippy + fmt, pinned
  toolchain, release artifacts built from tagged source. Needed for OSSign.
- **M0.6 — Development test-sign installer** (done): WinUSB INF, interactive
  install/uninstall scripts with warnings, double confirm, BitLocker check,
  per-user certificate and catalog, test signing on/off.
- **M1 — Bring-up**: attach the device, bind WinUSB to interface 0, read
  `GET_VERSION`/`GET_FIXED_PARAMS`, confirm bulk alt 0 and endpoint roles.
- **M2 — Control channel**: full protocol crate with unit tests on captured traces.
- **M3 — Streaming**: compressed depth and image decoders, frames out of the CLI.
- **M4 — Broker**: shared-memory and named-pipe fan-out; hot-plug.
- **M5 — Virtual camera**: Win11 MF media source DLL + host; Win10 DirectShow
  filter fallback.
- **M6 — Input mapping**: SendInput and ViGEmBus gamepad output.
- **M7 — Scanner**: calibration, point cloud, registration, mesh
  reconstruction, export.
- **M8 — Installer and signing**: INF/catalog, COM registration, ViGEmBus
  install, dependency install, OSSign signing in CI.

## 9. Risks and unknowns

- Bulk mode requires the firmware's compressed formats; decoder coverage across
  firmware versions (V5.7.x, V5.9.x) must be established on hardware.
- Endpoint role comment mismatch upstream (`0x81` vs `0x82`) — verify in M1.
- `nusb`/WinUSB has no isochronous path; if bulk fails, the fallback needs an
  in-box or user-mode iso strategy.
- Windows 10 fallback is DirectShow-only (not listed in the UWP Camera app).
- OSSign applications are currently **suspended** (as of 2026-12-28) and require
  **at least 6 months of project activity**. A new repo will not qualify at
  first. Plan: build CI and activity now, apply when OSSign reopens and the
  project meets the 6-month rule. Until then use test signing or no signing.
- Kernel-mode signing (Attestation) is not standard OSSign; ask OSSign (EV and
  attestation are offered on request). We only need a kernel signature if we
  write our own kernel driver, or for the WinUSB catalog (see `docs/SIGNING.md`).

## 10. Decisions record

1. **Catalog/package signing**: OSSign (apply; follow their rules). Interim dev
   signing: test signing. — decided
2. **Gamepad backend**: ViGEmBus virtual Xbox 360 pad plus SendInput. — decided
3. **Windows 10 support**: Win10 build + DirectShow virtual-camera fallback. — decided
4. **GPG key**: `EAC0A2AE65CC6C9762DD6AF06877843761D5C6E6` (ends C6E6) — confirmed
5. **Scanner**: point cloud + mesh reconstruction in scope. — decided
6. **Licence and NOTICE**: GPL-3.0-or-later + NOTICE entries — confirmed
7. **Kernel driver**: allowed only if needed; UMDF/WinUSB preferred. — decided
