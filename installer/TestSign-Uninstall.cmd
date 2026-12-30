@echo off
rem SPDX-License-Identifier: GPL-3.0-or-later
rem Copyright (C) 2026 Gabriel J. Dungan (DunganSoft Technologies)
rem PrimeSenseDrv development test-signing uninstaller launcher.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0TestSign-Uninstall.ps1"
if errorlevel 1 pause
