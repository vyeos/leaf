# Installs (or updates) Leaf for the current user by downloading the latest
# release's installer and running it silently.
#
#   irm https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.ps1 | iex
#
# To uninstall (same as Settings > Apps > Leaf > Uninstall):
#
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/vyeos/leaf/main/scripts/install.ps1))) -Uninstall
#
# The installer puts Leaf in %LOCALAPPDATA%\Programs\Leaf and adds a Start
# menu entry, Leaf under "Open with" for PDFs, `leaf` on PATH and an entry in
# Settings > Apps. Nothing here needs administrator rights.

param(
    [switch]$Uninstall,
    # Run this installer instead of downloading the latest one.
    [string]$Installer
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue" # Invoke-WebRequest is far slower with the progress bar

$repo = "vyeos/leaf"
$dir = "$env:LOCALAPPDATA\Programs\Leaf"
$uninstallKey = "Software\Microsoft\Windows\CurrentVersion\Uninstall\{24137CB1-4D33-4945-ADBD-C7C5E50DC88E}_is1"

# Removes what the earlier, script-only installer added (before Leaf had a
# real installer), so it doesn't linger next to the new install.
function Remove-LegacyInstall {
    $classes = "HKCU:\Software\Classes"
    Remove-Item "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Leaf.lnk" -Force -ErrorAction SilentlyContinue
    Remove-Item "$classes\Leaf.PDF", "$classes\Applications\leaf.exe" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-ItemProperty "$classes\.pdf\OpenWithProgids" -Name "Leaf.PDF" -ErrorAction SilentlyContinue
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
    Get-Process leaf -ErrorAction SilentlyContinue | Stop-Process -Force
    $entry = Get-UninstallEntry
    if ($entry) {
        $uninstaller = $entry.UninstallString.Trim('"')
        Start-Process $uninstaller -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait
        # The uninstaller hands over to a copy of itself and returns early;
        # wait for that copy to finish.
        for ($i = 0; $i -lt 60 -and (Get-UninstallEntry); $i++) { Start-Sleep 1 }
        if (Get-UninstallEntry) { throw "Leaf's uninstaller did not finish. Try Settings > Apps > Leaf > Uninstall." }
    } elseif (Test-Path $dir) {
        Remove-LegacyInstall
    } else {
        Write-Host "Leaf is not installed."
        return
    }
    Write-Host "Leaf is uninstalled. Your settings are still in $env:APPDATA\Leaf; delete that folder to remove them too."
    return
}

if ($env:PROCESSOR_ARCHITECTURE -ne "AMD64") {
    throw "Leaf's Windows installer is for x64 PCs only. On this PC, build it from source: https://github.com/$repo/blob/main/BUILDING.md"
}

$temp = Join-Path ([IO.Path]::GetTempPath()) "leaf-install-$([guid]::NewGuid())"
New-Item -ItemType Directory $temp | Out-Null
try {
    if (-not $Installer) {
        $Installer = "$temp\leaf-windows-x64-setup.exe"
        Write-Host "Downloading Leaf..."
        Invoke-WebRequest "https://github.com/$repo/releases/latest/download/leaf-windows-x64-setup.exe" -OutFile $Installer -UseBasicParsing
    }
    if (-not (Get-UninstallEntry) -and (Test-Path $dir)) { Remove-LegacyInstall }

    Write-Host "Installing Leaf..."
    $setup = Start-Process $Installer -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/CLOSEAPPLICATIONS" -Wait -PassThru
    if ($setup.ExitCode -ne 0) { throw "The Leaf installer failed (exit code $($setup.ExitCode))." }

    Write-Host ""
    Write-Host "Leaf is installed. Open it from the Start menu, or run 'leaf' in a new terminal."
    Write-Host "To make it the default for PDFs: Settings > Apps > Default apps > Leaf, or right-click a PDF > Open with > Choose another app > Leaf > Always."
}
finally {
    Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
}
