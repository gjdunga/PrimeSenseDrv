# Test signing (development only)

Status: development tooling. Not a production signature. Read the warning.

> **DEVELOPMENT ONLY.** These scripts enable Windows test signing, trust a
> self-signed certificate, and install a test-signed WinUSB driver. Test signing
> weakens driver security: any unsigned kernel driver can load. The software is
> provided "AS IS", without warranty of any kind. The authors are not
> responsible for data loss, system damage, security issues, or any other harm.
> Use at your own risk.

OSSign signing is the planned production route (see `docs/SIGNING.md`). Until
then, this is the local development route.

## Files

| File | Purpose |
|---|---|
| `driver/primesense.inf` | WinUSB INF for interface 0 (`MI_00`) of `VID_1D27&PID_0609`. Audio stays on `usbaudio.sys`. |
| `installer/TestSign-Install.cmd` | Double-click launcher for the installer. |
| `installer/TestSign-Install.ps1` | Interactive installer (asks for admin). |
| `installer/TestSign-Uninstall.cmd` | Double-click launcher for the uninstaller. |
| `installer/TestSign-Uninstall.ps1` | Removes the driver, test signing, and the test certificate. |
| `installer/TestSign-Common.ps1` | Shared helper functions. |

`driver/primesense.cat` is **not** in git. The installer creates it for each
user, signs it with that user's test certificate, and the uninstaller deletes it.

## What the installer does

1. Shows the development-only warning. You must type `DEVONLY`.
2. Checks BitLocker and asks **twice**: type `YES`, then type `YES AGAIN`.
   If BitLocker is on, it shows how to save your recovery key first.
3. Asks you to **unplug the sensor** and waits until it is unplugged.
4. Checks for `signtool.exe` and `Inf2Cat.exe` (Windows SDK). If missing, it
   offers to install the Windows 11 SDK with `winget`.
5. Creates a test code-signing certificate for your user account
   (`CN=DunganSoft PrimeSenseDrv Test Signing (<user>)`, in `CurrentUser\My`),
   exports the public certificate to `%ProgramData%\PrimeSenseDrv\test-sign\`,
   and trusts it in `LocalMachine\Root` and `LocalMachine\TrustedPublisher`.
6. Runs `Inf2Cat` and signs `primesense.cat` with the user's test certificate.
7. Runs `bcdedit /set testsigning on`. If Secure Boot blocks it, it stops and
   explains what to do.
8. Asks you to reboot (type `REBOOT` to restart now, or Enter to reboot later).
9. After reboot, run the installer again. It sees the pending state, asks you
   to keep the sensor unplugged, and asks you to type `INSTALL`.
10. Adds the driver with `pnputil /add-driver primesense.inf /install`.
    Plug in the sensor after this. Windows installs the driver automatically.

## Uninstall

Run `installer/TestSign-Uninstall.cmd`. It removes the driver package, turns off
test signing (`bcdedit /deletevalue testsigning`), removes the test certificate
from your stores, and deletes the state file and catalog. Reboot afterwards.

## Limits

- Secure Boot on: `testsigning` cannot be enabled. Turn Secure Boot off in the
  firmware setup, or use a test VM.
- Changing boot settings can trigger a BitLocker recovery prompt. Save the key.
- Test signing is for development only. Do not ship these signed files as a
  release, and do not claim they are signed by OSSign or by DunganSoft for
  production.
- Windows 10 and Windows 11 x64 are the test targets. ARM64 is untested.
