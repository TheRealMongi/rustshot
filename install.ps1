# Install RustShot for the current Windows user.
$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$prefix = if ($env:RUSTSHOT_PREFIX) { $env:RUSTSHOT_PREFIX } else { Join-Path $env:LOCALAPPDATA "Programs\RustShot" }
$exeSrc = Join-Path $root "target\release\rustshot.exe"
$exeDst = Join-Path $prefix "rustshot.exe"
$iconDst = Join-Path $prefix "rustshot.ico"
$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$shortcut = Join-Path $startMenu "RustShot.lnk"

if (-not (Test-Path $exeSrc)) {
    Write-Host "Building RustShot..."
    Push-Location $root
    try {
        cargo build --release
    } finally {
        Pop-Location
    }
}

New-Item -ItemType Directory -Force -Path $prefix | Out-Null
Copy-Item -Force $exeSrc $exeDst

$png = Join-Path $prefix "rustshot.png"
& $exeDst --export-icon $png
if (Test-Path $png) {
    Copy-Item -Force $png $iconDst
}

$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($shortcut)
$link.TargetPath = $exeDst
$link.WorkingDirectory = $prefix
$link.WindowStyle = 1
$link.Description = "Local screenshot picker with region, window, and save preview"
if (Test-Path $iconDst) {
    $link.IconLocation = "$iconDst,0"
} else {
    $link.IconLocation = "$exeDst,0"
}
$link.Save()

$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not $userPath) { $userPath = "" }
$parts = $userPath.Split(";") | Where-Object { $_ -ne "" }
if ($parts -notcontains $prefix) {
    $newPath = if ($userPath.Trim() -eq "") { $prefix } else { "$userPath;$prefix" }
    [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    Write-Host "Added $prefix to the user PATH. Open a new terminal to use rustshot."
}

Write-Host "Installed $exeDst"
Write-Host "Open RustShot from the Start Menu, or run rustshot.exe"
