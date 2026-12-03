# Installs (or updates) Quire for the current user by downloading the latest
# release's installer and running it silently.
#
#   irm https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.ps1 | iex
#
# To uninstall (same as Settings > Apps > Quire > Uninstall):
#
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.ps1))) -Uninstall
#
# The installer puts Quire in %LOCALAPPDATA%\Programs\Quire and adds a Start
# menu entry, Quire under "Open with" for PDFs, `quire` on PATH and an entry in
# Settings > Apps. Nothing here needs administrator rights.

param(
    [switch]$Uninstall,
    # Run this installer instead of downloading the latest one.
    [string]$Installer
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue" # Invoke-WebRequest is far slower with the progress bar

$repo = "vyeos/quire"
$dir = "$env:LOCALAPPDATA\Programs\Quire"
$uninstallKey = "Software\Microsoft\Windows\CurrentVersion\Uninstall\{24137CB1-4D33-4945-ADBD-C7C5E50DC88E}_is1"

# Removes what the earlier, script-only installer added (before Quire had a
# real installer), so it doesn't linger next to the new install.
function Remove-LegacyInstall {
    $classes = "HKCU:\Software\Classes"
    Remove-Item "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Quire.lnk" -Force -ErrorAction SilentlyContinue
    Remove-Item "$classes\Quire.PDF", "$classes\Applications\quire.exe" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-ItemProperty "$classes\.pdf\OpenWithProgids" -Name "Quire.PDF" -ErrorAction SilentlyContinue
    Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
    $path = [Environment]::GetEnvironmentVariable("Path", "User") -split ";" | Where-Object { $_ -and $_ -ne $dir }
    [Environment]::SetEnvironmentVariable("Path", ($path -join ";"), "User")
}

function Get-UninstallEntry {
    foreach ($root in "HKCU:", "HKLM:") {
        $entry = Get-ItemProperty "$root\$uninstallKey" -ErrorAction SilentlyContinue
        if ($entry) { return $entry }
    }
}

if ($Uninstall) {
    Get-Process quire -ErrorAction SilentlyContinue | Stop-Process -Force
    $entry = Get-UninstallEntry
    if ($entry) {
        $uninstaller = $entry.UninstallString.Trim('"')
        Start-Process $uninstaller -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait
        # The uninstaller hands over to a copy of itself and returns early;
        # wait for that copy to finish.
        for ($i = 0; $i -lt 60 -and (Get-UninstallEntry); $i++) { Start-Sleep 1 }
        if (Get-UninstallEntry) { throw "Quire's uninstaller did not finish. Try Settings > Apps > Quire > Uninstall." }
    } elseif (Test-Path $dir) {
        Remove-LegacyInstall
    } else {
        Write-Host "Quire is not installed."
        return
    }
    Write-Host "Quire is uninstalled. Your settings are still in $env:APPDATA\Quire; delete that folder to remove them too."
    return
}

if ($env:PROCESSOR_ARCHITECTURE -ne "AMD64") {
    throw "Quire's Windows installer is for x64 PCs only. On this PC, build it from source: https://github.com/$repo/blob/main/BUILDING.md"
}

$temp = Join-Path ([IO.Path]::GetTempPath()) "quire-install-$([guid]::NewGuid())"
New-Item -ItemType Directory $temp | Out-Null
try {
    if (-not $Installer) {
        $Installer = "$temp\quire-windows-x64-setup.exe"
        Write-Host "Downloading Quire..."
        Invoke-WebRequest "https://github.com/$repo/releases/latest/download/quire-windows-x64-setup.exe" -OutFile $Installer -UseBasicParsing
    }
    if (-not (Get-UninstallEntry) -and (Test-Path $dir)) { Remove-LegacyInstall }

    Write-Host "Installing Quire..."
    $setup = Start-Process $Installer -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/CLOSEAPPLICATIONS" -Wait -PassThru
    if ($setup.ExitCode -ne 0) { throw "The Quire installer failed (exit code $($setup.ExitCode))." }

    Write-Host ""
    Write-Host "Quire is installed. Open it from the Start menu, or run 'quire' in a new terminal."
    Write-Host "To make it the default for PDFs: Settings > Apps > Default apps > Quire, or right-click a PDF > Open with > Choose another app > Quire > Always."
}
finally {
    Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
}
