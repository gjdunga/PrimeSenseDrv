# PrimeSenseDrv

A Windows 10 and Windows 11 driver stack and toolkit for the PrimeSense Carmine /
PS1080 depth sensor (`VID 1D27`, `PID 0600/0601/0609`), written in Rust.

The sensor can be used as:

- a **video camera** (Windows 11 native virtual camera; Windows 10 DirectShow fallback),
- a **game controller** (gesture input to keyboard/mouse, or a virtual Xbox 360
  gamepad through ViGEmBus),
- a **3D scanner** (point cloud capture and mesh reconstruction).

## User-mode first

This project writes no kernel-mode code unless a feature cannot be done in user
mode. It binds Microsoft's in-box **WinUSB** to the sensor's vendor interface
(interface 0) with a signed INF, and leaves the USB Audio microphone interfaces
on Microsoft's `usbaudio.sys`. The default gamepad path uses the signed
third-party **ViGEmBus** driver.

## Status

Early stage. Architecture, protocol findings, milestones, risks and the
decisions record are in [`docs/PLAN.md`](docs/PLAN.md). Signing requirements are
in [`docs/SIGNING.md`](docs/SIGNING.md).

### Development test-signing installer

For now, `installer/TestSign-Install.cmd` walks through the local development
test-signing flow: warning, BitLocker double check, unplug reminder, Windows SDK
tools, per-user test certificate, signed `primesense.cat`, `bcdedit` test
signing, reboot, then driver install. `installer/TestSign-Uninstall.cmd` removes
it all. **Development only.** See [`docs/TEST-SIGNING.md`](docs/TEST-SIGNING.md).

### Linux

Linux work is on the `linux` branch (`docs/PLAN-LINUX.md`). The sensor is
used from user space through `usbfs` (`nusb`); no custom kernel module is
used, and interface 0 is claimed while the audio interfaces stay on
`snd-usb-audio`.

Workspace crates:

- `primesense-core` — PS1080 host protocol, version info, fixed parameters and
  the control-channel sensor client (unit-tested, no OS dependency).
- `primesense-usb` — Linux `usbfs` backend (`nusb`).
- `primesense-cli` — `primesense` command-line bring-up tool (`list`,
  `version`, `params`, `mode`, `info`).

Build and test on Linux (including WSL2 Ubuntu):

```sh
sudo cp packaging/udev/60-primesense.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
cargo test --workspace
cargo run -p primesense-cli -- list
```

## Licence

GPL-3.0-or-later — see [`LICENSE`](LICENSE). Upstream references are in
[`NOTICE`](NOTICE).

## Author

Gabriel J. Dungan <gjdunga@gmail.com> — DunganSoft Technologies.
