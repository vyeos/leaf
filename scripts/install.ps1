# Installs (or updates) Quire for the current user, from the latest GitHub release.
#
#   irm https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.ps1 | iex
#
# To uninstall:
#
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/vyeos/quire/main/scripts/install.ps1))) -Uninstall
#
# Puts Quire and PDFium in %LOCALAPPDATA%\Programs\Quire, adds a Start menu
# entry, adds Quire to "Open with" for PDFs and puts it on the user PATH.
# Nothing here needs administrator rights.

param(
    [switch]$Uninstall,
    # Install from a downloaded archive instead of the latest release.
    [string]$Archive
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue" # Invoke-WebRequest is far slower with the progress bar

$repo = "vyeos/quire"
$dir = "$env:LOCALAPPDATA\Programs\Quire"
$exe = "$dir\quire.exe"
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Quire.lnk"
$classes = "HKCU:\Software\Classes"

function Set-UserPath([string[]]$Entries) {
    [Environment]::SetEnvironmentVariable("Path", (($Entries | Where-Object { $_ }) -join ";"), "User")
}

function Stop-Quire {
    $running = Get-Process quire -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }
    if ($running) {
        Write-Host "Closing the running Quire..."
        $running | Stop-Process -Force
        Start-Sleep -Milliseconds 500
    }
}

if ($Uninstall) {
    Stop-Quire
    Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $shortcut -Force -ErrorAction SilentlyContinue
    Remove-Item "$classes\Quire.PDF", "$classes\Applications\quire.exe" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-ItemProperty "$classes\.pdf\OpenWithProgids" -Name "Quire.PDF" -ErrorAction SilentlyContinue
    Set-UserPath (([Environment]::GetEnvironmentVariable("Path", "User") -split ";") | Where-Object { $_ -ne $dir })
    Write-Host "Quire is uninstalled. Your settings are still in $env:APPDATA\Quire; delete that folder to remove them too."
    return
}

if ($env:PROCESSOR_ARCHITECTURE -ne "AMD64") {
    throw "Quire's Windows download is for x64 PCs only. On this PC, build it from source: https://github.com/$repo/blob/main/BUILDING.md"
}

$temp = Join-Path ([IO.Path]::GetTempPath()) "quire-install-$([guid]::NewGuid())"
New-Item -ItemType Directory $temp | Out-Null
try {
    if (-not $Archive) {
        $Archive = "$temp\quire-windows-x64.zip"
        Write-Host "Downloading Quire..."
        Invoke-WebRequest "https://github.com/$repo/releases/latest/download/quire-windows-x64.zip" -OutFile $Archive -UseBasicParsing
    }
    Expand-Archive $Archive -DestinationPath "$temp\quire"

    Stop-Quire
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item "$temp\quire\*" $dir -Force

    # Start menu entry, so Windows Search finds Quire.
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
    $link.TargetPath = $exe
    $link.Save()

    # `quire` and `quire file.pdf` in any new terminal.
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User") -split ";"
    if ($userPath -notcontains $dir) { Set-UserPath ($userPath + $dir) }

    # "Open with" for PDFs.
    $open = "`"$exe`" `"%1`""
    foreach ($key in "Quire.PDF\DefaultIcon", "Quire.PDF\shell\open\command", ".pdf\OpenWithProgids",
                     "Applications\quire.exe\SupportedTypes", "Applications\quire.exe\shell\open\command") {
        if (-not (Test-Path "$classes\$key")) { New-Item -Path "$classes\$key" -Force | Out-Null }
    }
    Set-Item "$classes\Quire.PDF" -Value "PDF Document"
    Set-Item "$classes\Quire.PDF\DefaultIcon" -Value "`"$exe`",0"
    Set-Item "$classes\Quire.PDF\shell\open\command" -Value $open
    Set-Item "$classes\Applications\quire.exe\shell\open\command" -Value $open
    New-ItemProperty "$classes\Applications\quire.exe" -Name FriendlyAppName -Value "Quire" -Force | Out-Null
    New-ItemProperty "$classes\Applications\quire.exe\SupportedTypes" -Name ".pdf" -Value "" -Force | Out-Null
    New-ItemProperty "$classes\.pdf\OpenWithProgids" -Name "Quire.PDF" -PropertyType None -Value ([byte[]]@()) -Force | Out-Null

    Write-Host ""
    Write-Host "Quire is installed. Open it from the Start menu, or run 'quire' in a new terminal."
    Write-Host "To make it the default for PDFs: right-click a PDF > Open with > Choose another app > Quire > Always."
}
finally {
    Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
}
