# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Gabriel J. Dungan (DunganSoft Technologies)
#
# PrimeSenseDrv development test-signing helpers.
# Shared by TestSign-Install.ps1 and TestSign-Uninstall.ps1.

$script:TestSignDataDir   = Join-Path $env:ProgramData "PrimeSenseDrv\test-sign"
$script:TestSignStateFile = Join-Path $script:TestSignDataDir "state.json"
$script:TestCertSubject   = "CN=DunganSoft PrimeSenseDrv Test Signing"

function Show-DevelopmentWarning {
    Clear-Host
    Write-Host ("=" * 78) -ForegroundColor Red
    Write-Host "  DEVELOPMENT ONLY - TEST SIGNING - DO NOT USE ON A PRODUCTION MACHINE" -ForegroundColor Red
    Write-Host ("=" * 78) -ForegroundColor Red
    Write-Host ""
    Write-Host "  This tool enables Windows test signing, trusts a self-signed" -ForegroundColor Yellow
    Write-Host "  certificate, and installs a test-signed WinUSB driver for the" -ForegroundColor Yellow
    Write-Host "  PrimeSense Carmine depth sensor." -ForegroundColor Yellow
    Write-Host ""
    Write-Host "  RISKS:"
    Write-Host "  * Test signing weakens driver security on this PC."
    Write-Host "    ANY unsigned kernel driver can load while it is enabled."
    Write-Host "  * Changing boot settings can make BitLocker ask for the"
    Write-Host "    recovery key. Save your recovery key before you continue."
    Write-Host "  * The self-signed test certificate is trusted on this PC only."
    Write-Host ""
    Write-Host "  THE SOFTWARE IS PROVIDED 'AS IS', WITHOUT WARRANTY OF ANY KIND."
    Write-Host "  THE AUTHORS ARE NOT RESPONSIBLE FOR DATA LOSS, SYSTEM DAMAGE,"
    Write-Host "  SECURITY ISSUES, OR ANY OTHER HARM. USE AT YOUR OWN RISK."
    Write-Host "  License: GPL-3.0-or-later. This is not a production signature."
    Write-Host ("=" * 78) -ForegroundColor Red
    Write-Host ""
}

function Read-ExactConfirm {
    param(
        [Parameter(Mandatory = $true)][string]$Prompt,
        [Parameter(Mandatory = $true)][string]$Expected
    )
    $answer = Read-Host -Prompt $Prompt
    return ($answer -ceq $Expected)
}

function Test-IsAdministrator {
    $identity  = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Start-ElevatedSelf {
    param([Parameter(Mandatory = $true)][string]$ScriptPath)
    $arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $ScriptPath + '"'
    try {
        Start-Process -FilePath "powershell.exe" -Verb RunAs -ArgumentList $arguments | Out-Null
        return $true
    } catch {
        Write-Host "Elevation was cancelled or failed: $($_.Exception.Message)" -ForegroundColor Red
        return $false
    }
}

function Get-PrimeSenseDevice {
    try {
        $devices = @(Get-PnpDevice -PresentOnly -ErrorAction Stop |
            Where-Object { $_.InstanceId -like "USB\VID_1D27&PID_0609*" })
        return $devices
    } catch {
        return @()
    }
}

function Find-SdkTool {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [string]$PreferArch = "x64"
    )
    $roots = @()
    if (${env:ProgramFiles(x86)}) { $roots += (Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin") }
    if ($env:ProgramFiles)       { $roots += (Join-Path $env:ProgramFiles "Windows Kits\10\bin") }
    $all = @()
    foreach ($root in $roots) {
        if (Test-Path $root) {
            $all += @(Get-ChildItem -Path $root -Recurse -Filter $Name -File -ErrorAction SilentlyContinue)
        }
    }
    if ($all.Count -eq 0) { return $null }
    $preferred = @($all | Where-Object { $_.FullName -like "*\$PreferArch\$Name" } | Sort-Object FullName -Descending)
    if ($preferred.Count -gt 0) { return $preferred[0].FullName }
    return (@($all | Sort-Object FullName -Descending)[0].FullName)
}

function Get-BitLockerProtectionState {
    try {
        $volume = Get-BitLockerVolume -MountPoint $env:SystemDrive -ErrorAction Stop
        return [string]$volume.ProtectionStatus
    } catch {
    }
    try {
        $text = (& manage-bde.exe -status $env:SystemDrive 2>&1 | Out-String)
        if ($text -match "(?im)Protection Status:\s*(?:Protection\s+)?(On|Off)") {
            return $Matches[1]
        }
    } catch {
    }
    return "Unknown"
}

function Get-TestSigningState {
    try {
        $text = (& bcdedit.exe /enum "{current}" 2>&1 | Out-String)
        if ($text -match "(?im)^\s*testsigning\s+(Yes|No)\b") {
            return $Matches[1]
        }
    } catch {
    }
    return "Unknown"
}

function Read-TestSignState {
    if (Test-Path $script:TestSignStateFile) {
        try {
            return (Get-Content -Path $script:TestSignStateFile -Raw | ConvertFrom-Json)
        } catch {
            return $null
        }
    }
    return $null
}

function Save-TestSignState {
    param([Parameter(Mandatory = $true)]$State)
    if (-not (Test-Path $script:TestSignDataDir)) {
        New-Item -ItemType Directory -Force -Path $script:TestSignDataDir | Out-Null
    }
    $State | ConvertTo-Json -Depth 4 | Set-Content -Path $script:TestSignStateFile -Encoding UTF8
}

function Get-CertificateFromStore {
    param(
        [Parameter(Mandatory = $true)][string]$StorePath,
        [Parameter(Mandatory = $true)][string]$Thumbprint
    )
    return (Get-Item -Path (Join-Path $StorePath $Thumbprint) -ErrorAction SilentlyContinue)
}

function Install-TrustedCertificate {
    param(
        [Parameter(Mandatory = $true)][string]$CerPath,
        [Parameter(Mandatory = $true)][string]$Thumbprint
    )
    foreach ($store in @("Cert:\LocalMachine\Root", "Cert:\LocalMachine\TrustedPublisher")) {
        if (-not (Get-CertificateFromStore -StorePath $store -Thumbprint $Thumbprint)) {
            Import-Certificate -FilePath $CerPath -CertStoreLocation $store | Out-Null
        }
    }
}

function Remove-CertificateByThumbprint {
    param([Parameter(Mandatory = $true)][string]$Thumbprint)
    $stores = @(
        @("Root", "LocalMachine"),
        @("TrustedPublisher", "LocalMachine"),
        @("My", "CurrentUser")
    )
    foreach ($spec in $stores) {
        $store = New-Object System.Security.Cryptography.X509Certificates.X509Store($spec[0], $spec[1])
        try {
            $store.Open("ReadWrite")
            $found = $store.Certificates.Find(
                [System.Security.Cryptography.X509Certificates.X509FindType]::FindByThumbprint,
                $Thumbprint, $false)
            foreach ($cert in @($found)) { $store.Remove($cert) }
        } catch {
        } finally {
            $store.Close()
        }
    }
}
