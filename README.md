# PrimeSenseDrv

A user-mode Windows 11 driver stack and toolkit for the PrimeSense Carmine / PS1080
depth sensor (`VID 1D27`, `PID 0600/0601/0609`), written in Rust.

The sensor can be used as:

- a **video camera** (colour stream in normal Windows apps),
- a **game controller** (body/gesture input mapped to keyboard, mouse, or gamepad),
- a **3D scanner** (depth + colour exported as a point cloud).

## Non-kernel by design

This project ships **no kernel-mode code**. It binds Microsoft's in-box **WinUSB**
to the sensor's vendor interface (interface 0) with a signed INF, and leaves the
USB Audio microphone interfaces on Microsoft's `usbaudio.sys`. Everything in this
repository runs in user mode.

## Status

Planning stage. The architecture, protocol findings, milestones, risks and open
decisions are in [`docs/PLAN.md`](docs/PLAN.md). No code exists yet.

## Licence

GPL-3.0-or-later — see [`LICENSE`](LICENSE). Upstream references are listed in
[`NOTICE`](NOTICE).

## Author

Gabriel J. Dungan <gjdunga@gmail.com> — DunganSoft Technologies.
