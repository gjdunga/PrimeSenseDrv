# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Gabriel J. Dungan (DunganSoft Technologies)
#
# PrimeSenseDrv development test-signing installer.
# DEVELOPMENT ONLY. See docs/TEST-SIGNING.md.

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "TestSign-Common.ps1")

if (-not (Test-IsAdministrator)) {
    Write-Host "Administrator rights are required. Re-launching with elevation..." -ForegroundColor Yellow
    if (Start-ElevatedSelf -ScriptPath $PSCommandPath) { exit 0 } else { exit 1 }
}

$driverDir = Join-Path (Split-Path -Parent $PSScriptRoot) "driver"
$infPath   = Join-Path $driverDir "primesense.inf"
$catPath   = Join-Path $driverDir "primesense.cat"

Show-DevelopmentWarning
Write-Host "This installer is for DEVELOPMENT AND TESTING ONLY." -ForegroundColor Yellow
Write-Host ""
Write-Host "It will:"
Write-Host "  1. Ask you to UNPLUG the PrimeSense sensor first."
Write-Host "  2. Create a signing certificate for your user account."
Write-Host "  3. Trust that certificate on this PC (Local Machine stores)."
Write-Host "  4. Create and sign primesense.cat for this user."
Write-Host "  5. Turn on Windows test signing (bcdedit)."
Write-Host "  6. Ask you to reboot, then install the WinUSB driver."
Write-Host ""
if (-not (Read-ExactConfirm -Prompt "Type DEVONLY to continue, or press Enter to cancel: " -Expected "DEVONLY")) {
    Write-Host "Cancelled." -ForegroundColor Yellow
    exit 1
}

# --- BitLocker check and double confirmation -------------------------------

$bitlocker = Get-BitLockerProtectionState
Write-Host ""
Write-Host ("BitLocker protection on {0}: {1}" -f $env:SystemDrive, $bitlocker)
if ($bitlocker -eq "On") {
    Write-Host ""
    Write-Host "WARNING: BitLocker is ON." -ForegroundColor Yellow
    Write-Host "Changing boot settings (test signing) can make Windows ask for your"
    Write-Host "BitLocker recovery key. Save your recovery key BEFORE you continue:"
    Write-Host "  * Run:  manage-bde -protectors -get $env:SystemDrive"
    Write-Host "  * Or sign in at https://account.microsoft.com/devices/recoverykey"
}
Write-Host ""
Write-Host "Do you understand the risks and still want to continue?" -ForegroundColor Yellow
if (-not (Read-ExactConfirm -Prompt "Are you sure? Type YES to continue: " -Expected "YES")) {
    Write-Host "Cancelled." -ForegroundColor Yellow
    exit 1
}
if (-not (Read-ExactConfirm -Prompt "Are you really sure? Type YES AGAIN to continue: " -Expected "YES AGAIN")) {
    Write-Host "Cancelled." -ForegroundColor Yellow
    exit 1
}

# --- Decide the phase ------------------------------------------------------

$state   = Read-TestSignState
$signing = Get-TestSigningState
$needPrep = $true

if ($state -and $state.phase -eq "installed" -and $signing -eq "Yes") {
    Write-Host ""
    Write-Host "Test signing and the WinUSB driver are already installed." -ForegroundColor Green
    Write-Host "Plug in the sensor if it is not connected."
    Write-Host "To remove everything, run TestSign-Uninstall.cmd."
    Read-Host "Press Enter to close" | Out-Null
    exit 0
}

if ($state -and $state.phase -eq "reboot-pending") {
    if ($signing -eq "Yes") {
        $needPrep = $false
    } else {
        Write-Host ""
        Write-Host "Test signing is set, but the reboot has not happened yet." -ForegroundColor Yellow
        Write-Host "Reboot Windows, then run this installer again to install the driver."
        Read-Host "Press Enter to close" | Out-Null
        exit 0
    }
}

# ===========================================================================
# Phase 1: prepare (unplug, tools, certificate, catalog, test signing)
# ===========================================================================

if ($needPrep) {

    # The device must be unplugged so Windows installs the driver on plug-in.
    if (@(Get-PrimeSenseDevice).Count -gt 0) {
        Write-Host ""
        Write-Host "The PrimeSense sensor is plugged in. Please UNPLUG it now." -ForegroundColor Yellow
        Write-Host "The driver must be installed while the device is unplugged."
        while (@(Get-PrimeSenseDevice).Count -gt 0) {
            $null = Read-Host "Unplug the sensor, then press Enter (Ctrl+C to cancel)"
        }
    } else {
        Write-Host ""
        Write-Host "The PrimeSense sensor is not connected."
        Write-Host "Keep it UNPLUGGED until the installer finishes."
    }

    # Dependencies: signtool and Inf2Cat from the Windows SDK.
    Write-Host ""
    Write-Host "Checking signing tools (signtool, Inf2Cat)..."
    $signtool = Find-SdkTool -Name "signtool.exe" -PreferArch "x64"
    $inf2cat  = Find-SdkTool -Name "Inf2Cat.exe" -PreferArch "x86"
    if (-not $signtool -or -not $inf2cat) {
        Write-Host "Windows SDK signing tools were not found." -ForegroundColor Yellow
        $wingetExe = $null
        $wingetCmd = Get-Command winget.exe -ErrorAction SilentlyContinue
        if ($wingetCmd) {
            $wingetExe = $wingetCmd.Source
        } else {
            $candidate = Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps\winget.exe"
            if (Test-Path $candidate) { $wingetExe = $candidate }
        }
        if ($wingetExe) {
            if (Read-ExactConfirm -Prompt "Install the Windows 11 SDK (10.0.26100) now with winget? Type SDK: " -Expected "SDK") {
                & $wingetExe install --id Microsoft.WindowsSDK.10.0.26100 --exact --silent `
                    --accept-source-agreements --accept-package-agreements
                Write-Host "winget finished with exit code $LASTEXITCODE."
            }
        }
        $signtool = Find-SdkTool -Name "signtool.exe" -PreferArch "x64"
        $inf2cat  = Find-SdkTool -Name "Inf2Cat.exe" -PreferArch "x86"
        if (-not $signtool -or -not $inf2cat) {
            Write-Host "Could not find signtool.exe and Inf2Cat.exe." -ForegroundColor Red
            Write-Host "Install the Windows SDK manually:"
            Write-Host "  https://developer.microsoft.com/windows/downloads/windows-sdk/"
            Read-Host "Press Enter to close" | Out-Null
            exit 1
        }
    }
    Write-Host "  signtool: $signtool"
    Write-Host "  Inf2Cat : $inf2cat"

    # Per-user test signing certificate.
    $thumb = $null
    if ($state -and $state.thumbprint) {
        if (Get-CertificateFromStore -StorePath "Cert:\CurrentUser\My" -Thumbprint $state.thumbprint) {
            $thumb = $state.thumbprint
        }
    }
    if (-not $thumb) {
        Write-Host ""
        Write-Host "Creating a test signing certificate for $env:USERNAME..."
        $subject = "$($script:TestCertSubject) ($env:USERNAME)"
        $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject `
            -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 `
            -CertStoreLocation "Cert:\CurrentUser\My" -NotAfter (Get-Date).AddYears(1)
        $thumb = $cert.Thumbprint
    } else {
        $cert = Get-CertificateFromStore -StorePath "Cert:\CurrentUser\My" -Thumbprint $thumb
        Write-Host "Using existing test signing certificate (thumbprint $thumb)."
    }
    Write-Host "  Subject    : $($cert.Subject)"
    Write-Host "  Thumbprint : $thumb"

    # Export the public certificate and trust it on this PC.
    if (-not (Test-Path $script:TestSignDataDir)) {
        New-Item -ItemType Directory -Force -Path $script:TestSignDataDir | Out-Null
    }
    $cerPath = Join-Path $script:TestSignDataDir "primesense-test.cer"
    Export-Certificate -Cert $cert -FilePath $cerPath -Force | Out-Null
    Install-TrustedCertificate -CerPath $cerPath -Thumbprint $thumb
    Write-Host "  Certificate exported and trusted (Local Machine Root + TrustedPublisher)."

    # Per-user catalog: Inf2Cat, then sign with the user's test certificate.
    Write-Host ""
    Write-Host "Creating and signing the catalog (primesense.cat)..."
    if (-not (Test-Path $infPath)) {
        Write-Host "Missing INF file: $infPath" -ForegroundColor Red
        Read-Host "Press Enter to close" | Out-Null
        exit 1
    }
    if (Test-Path $catPath) { Remove-Item -Path $catPath -Force }
    $os = "10_X64"
    if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { $os = "10_ARM64" }
    & $inf2cat /driver:$driverDir /os:$os
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Inf2Cat failed (exit code $LASTEXITCODE)." -ForegroundColor Red
        Read-Host "Press Enter to close" | Out-Null
        exit 1
    }
    if (-not (Test-Path $catPath)) {
        Write-Host "Inf2Cat did not create $catPath." -ForegroundColor Red
        Read-Host "Press Enter to close" | Out-Null
        exit 1
    }
    & $signtool sign /fd SHA256 /sha1 $thumb $catPath
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Signing the catalog failed (exit code $LASTEXITCODE)." -ForegroundColor Red
        Read-Host "Press Enter to close" | Out-Null
        exit 1
    }
    & $signtool verify /pa /v $catPath
    if ($LASTEXITCODE -ne 0) {
        Write-Host "WARNING: the catalog signature did not verify." -ForegroundColor Yellow
        Write-Host "Driver installation may fail. Check the certificate trust stores."
    }

    # Enable test signing.
    Write-Host ""
    Write-Host "Enabling test signing (bcdedit /set testsigning on)..."
    & bcdedit.exe /set testsigning on | Out-Host
    Start-Sleep -Milliseconds 300
    if ((Get-TestSigningState) -ne "Yes") {
        Write-Host "Could not enable test signing." -ForegroundColor Red
        Write-Host "If Secure Boot is ON, test signing is blocked."
        Write-Host "Turn Secure Boot off in the firmware setup, or use a test VM."
        Read-Host "Press Enter to close" | Out-Null
        exit 1
    }

    $newState = [pscustomobject]@{
        phase         = "reboot-pending"
        thumbprint    = $thumb
        subject       = $cert.Subject
        certPath      = $cerPath
        driverInf     = $infPath
        publishedName = ""
        createdAt     = (Get-Date).ToString("o")
    }
    Save-TestSignState -State $newState

    Write-Host ""
    Write-Host "Test signing is enabled. Windows MUST reboot before the driver can be installed." -ForegroundColor Yellow
    if (Read-ExactConfirm -Prompt "Type REBOOT to restart now, or press Enter to reboot later: " -Expected "REBOOT") {
        Restart-Computer -Force
        exit 0
    }
    Write-Host "Reboot Windows, then run this installer again to finish the driver install."
    Read-Host "Press Enter to close" | Out-Null
    exit 0
}

# ===========================================================================
# Phase 2: after reboot - install the test-signed driver
# ===========================================================================

$state = Read-TestSignState
if (-not $state -or -not $state.thumbprint) {
    Write-Host "State file is missing. Run the installer again from the beginning." -ForegroundColor Red
    Read-Host "Press Enter to close" | Out-Null
    exit 1
}

if (-not (Get-CertificateFromStore -StorePath "Cert:\CurrentUser\My" -Thumbprint $state.thumbprint)) {
    Write-Host "The test signing certificate is missing. Run the installer again from the beginning." -ForegroundColor Red
    Read-Host "Press Enter to close" | Out-Null
    exit 1
}

if (@(Get-PrimeSenseDevice).Count -gt 0) {
    Write-Host ""
    Write-Host "The PrimeSense sensor is plugged in. Please UNPLUG it before the driver install." -ForegroundColor Yellow
    while (@(Get-PrimeSenseDevice).Count -gt 0) {
        $null = Read-Host "Unplug the sensor, then press Enter (Ctrl+C to cancel)"
    }
}

Write-Host ""
Write-Host "Ready to install the test-signed driver package:"
Write-Host "  INF: $infPath"
Write-Host "  CAT: $catPath"
Write-Host "The sensor must stay UNPLUGGED until this finishes."
Write-Host "Windows will install the driver when you plug the sensor in later."
Write-Host ""
if (-not (Read-ExactConfirm -Prompt "Type INSTALL to install the driver now: " -Expected "INSTALL")) {
    Write-Host "Cancelled." -ForegroundColor Yellow
    exit 1
}

if (-not (Test-Path $infPath)) {
    Write-Host "Missing INF file: $infPath" -ForegroundColor Red
    Read-Host "Press Enter to close" | Out-Null
    exit 1
}
if (-not (Test-Path $catPath)) {
    Write-Host "Missing catalog: $catPath. Re-run the installer from the beginning." -ForegroundColor Red
    Read-Host "Press Enter to close" | Out-Null
    exit 1
}

$pnputil = Join-Path $env:SystemRoot "System32\pnputil.exe"
$output = (& $pnputil /add-driver $infPath /install 2>&1 | Out-String)
Write-Host $output
if ($LASTEXITCODE -ne 0) {
    Write-Host "pnputil failed (exit code $LASTEXITCODE)." -ForegroundColor Red
    Read-Host "Press Enter to close" | Out-Null
    exit 1
}

$published = ""
if ($output -match "(oem\d+\.inf)") { $published = $Matches[1] }
$state.phase = "installed"
$state | Add-Member -NotePropertyName publishedName -NotePropertyValue $published -Force
Save-TestSignState -State $state

Write-Host ""
Write-Host "SUCCESS: test-signed WinUSB driver installed." -ForegroundColor Green
Write-Host "Now PLUG IN the PrimeSense sensor."
Write-Host "Windows should install the driver automatically."
Write-Host "Check Device Manager -> 'Universal Serial Bus devices' ->"
Write-Host "  'PrimeSense Carmine Depth Sensor (WinUSB)'."
Write-Host "The USB Audio microphone keeps the in-box Windows driver."
Write-Host ""
Write-Host "To undo everything (driver, test signing, certificate), run"
Write-Host "TestSign-Uninstall.cmd, then reboot."
Read-Host "Press Enter to close" | Out-Null
