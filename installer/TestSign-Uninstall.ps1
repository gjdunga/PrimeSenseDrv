# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Gabriel J. Dungan (DunganSoft Technologies)
#
# PrimeSenseDrv development test-signing uninstaller.
# Removes the test-signed driver package, turns off test signing, and removes
# the test certificate. See docs/TEST-SIGNING.md.

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "TestSign-Common.ps1")

if (-not (Test-IsAdministrator)) {
    Write-Host "Administrator rights are required. Re-launching with elevation..." -ForegroundColor Yellow
    if (Start-ElevatedSelf -ScriptPath $PSCommandPath) { exit 0 } else { exit 1 }
}

Show-DevelopmentWarning
Write-Host "This uninstaller is for DEVELOPMENT AND TESTING ONLY." -ForegroundColor Yellow
Write-Host ""
Write-Host "It will:"
Write-Host "  1. Remove the PrimeSenseDrv WinUSB driver package (if present)."
Write-Host "  2. Turn OFF Windows test signing (bcdedit /deletevalue testsigning)."
Write-Host "  3. Remove the PrimeSenseDrv test certificate from your stores."
Write-Host "  4. Delete the test-signing state file and the signed catalog."
Write-Host "You must reboot after this."
Write-Host ""
if (-not (Read-ExactConfirm -Prompt "Type UNINSTALL to continue, or press Enter to cancel: " -Expected "UNINSTALL")) {
    Write-Host "Cancelled." -ForegroundColor Yellow
    exit 1
}

$state = Read-TestSignState
$pnputil = Join-Path $env:SystemRoot "System32\pnputil.exe"

# --- 1. Driver packages ----------------------------------------------------

$packageNames = @()
if ($state -and $state.publishedName) { $packageNames += [string]$state.publishedName }

try {
    $enumText = (& $pnputil /enum-drivers 2>&1 | Out-String)
    $blocks = $enumText -split "(?:\r?\n){2,}"
    foreach ($block in $blocks) {
        if ($block -match "(?im)^\s*Original Name:\s*primesense\.inf\s*$") {
            if ($block -match "(?im)^\s*Published Name:\s*(oem\d+\.inf)\s*$") {
                $packageNames += $Matches[1]
            }
        }
    }
} catch {
}

$packageNames = @($packageNames | Where-Object { $_ } | Select-Object -Unique)
if ($packageNames.Count -eq 0) {
    Write-Host "No PrimeSenseDrv driver package found in the driver store."
} else {
    foreach ($name in $packageNames) {
        Write-Host "Removing driver package $name ..."
        & $pnputil /delete-driver $name /uninstall /force | Out-Host
    }
}

# --- 2. Turn off test signing ----------------------------------------------

Write-Host ""
Write-Host "Turning off test signing (bcdedit /deletevalue testsigning)..."
& bcdedit.exe /deletevalue testsigning | Out-Host
Start-Sleep -Milliseconds 300
if ((Get-TestSigningState) -eq "Yes") {
    Write-Host "WARNING: test signing still appears enabled. Check with: bcdedit /enum {current}" -ForegroundColor Yellow
}

# --- 3. Remove the test certificate ---------------------------------------

$thumbprints = @()
if ($state -and $state.thumbprint) { $thumbprints += [string]$state.thumbprint }

try {
    $myStore = New-Object System.Security.Cryptography.X509Certificates.X509Store("My", "CurrentUser")
    $myStore.Open("ReadWrite")
    $found = $myStore.Certificates.Find(
        [System.Security.Cryptography.X509Certificates.X509FindType]::FindBySubjectName,
        "DunganSoft PrimeSenseDrv Test Signing", $false)
    foreach ($cert in @($found)) {
        $thumbprints += $cert.Thumbprint
        $myStore.Remove($cert)
    }
    $myStore.Close()
} catch {
    Write-Host "Could not scan CurrentUser\My for test certificates: $($_.Exception.Message)" -ForegroundColor Yellow
}

$thumbprints = @($thumbprints | Where-Object { $_ } | Select-Object -Unique)
if ($thumbprints.Count -eq 0) {
    Write-Host "No PrimeSenseDrv test certificate found."
} else {
    foreach ($thumb in $thumbprints) {
        Write-Host "Removing test certificate $thumb ..."
        Remove-CertificateByThumbprint -Thumbprint $thumb
    }
}

# --- 4. Remove state, signed catalog, exported certificate ----------------

if (Test-Path $script:TestSignDataDir) {
    Remove-Item -Path $script:TestSignDataDir -Recurse -Force
}
$parent = Join-Path $env:ProgramData "PrimeSenseDrv"
if ((Test-Path $parent) -and -not (Get-ChildItem -Path $parent -Force)) {
    Remove-Item -Path $parent -Force
}
$catPath = Join-Path (Join-Path (Split-Path -Parent $PSScriptRoot) "driver") "primesense.cat"
if (Test-Path $catPath) { Remove-Item -Path $catPath -Force }

Write-Host ""
Write-Host "Test signing removal is complete." -ForegroundColor Green
Write-Host "REBOOT Windows now. Then unplug and replug the sensor."
Write-Host "The vendor interface will show an error again until a signed driver is installed."
Read-Host "Press Enter to close" | Out-Null
