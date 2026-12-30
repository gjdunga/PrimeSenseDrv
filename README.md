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

Planning stage. Architecture, protocol findings, milestones, risks and the
decisions record are in [`docs/PLAN.md`](docs/PLAN.md). Signing requirements are
in [`docs/SIGNING.md`](docs/SIGNING.md). No code exists yet.

## Licence

GPL-3.0-or-later — see [`LICENSE`](LICENSE). Upstream references are in
[`NOTICE`](NOTICE).

## Author

Gabriel J. Dungan <gjdunga@gmail.com> — DunganSoft Technologies.
