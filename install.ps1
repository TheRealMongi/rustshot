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
    # Wrap the 256x256 PNG inside a valid single-image ICO container.
    $pngBytes = [System.IO.File]::ReadAllBytes($png)
    $ms = New-Object System.IO.MemoryStream
    $bw = New-Object System.IO.BinaryWriter($ms)
    try {
        $bw.Write([uint16]0)                # Reserved
        $bw.Write([uint16]1)                # Type: ICO
        $bw.Write([uint16]1)                # Image count
        $bw.Write([byte]0)                  # Width (0 = 256 px)
        $bw.Write([byte]0)                  # Height (0 = 256 px)
        $bw.Write([byte]0)                  # Palette colors
        $bw.Write([byte]0)                  # Reserved
        $bw.Write([uint16]1)                # Color planes
        $bw.Write([uint16]32)               # Bits per pixel
        $bw.Write([uint32]$pngBytes.Length) # Image size in bytes
        $bw.Write([uint32]22)               # Offset to PNG data
        $bw.Write($pngBytes)
        $bw.Flush()
        [System.IO.File]::WriteAllBytes($iconDst, $ms.ToArray())
    } finally {
        $bw.Dispose()
        $ms.Dispose()
    }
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
