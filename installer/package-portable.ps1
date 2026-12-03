# Packages a zero-install, zero-registry Portable ZIP (`dist/Halcyon-Portable-x64.zip`).
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$stage = Join-Path $root "dist\portable-stage\Halcyon-Portable"
$zipOut = Join-Path $root "dist\Halcyon-Portable-x64.zip"

if (Test-Path (Join-Path $root "dist\portable-stage")) {
    Remove-Item -Recurse -Force (Join-Path $root "dist\portable-stage")
}
if (Test-Path $zipOut) {
    Remove-Item -Force $zipOut
}

New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item (Join-Path $root "target\release\halcyon.exe") $stage -Force
Copy-Item (Join-Path $root "target\release\halcyon-shell.exe") $stage -Force
Copy-Item (Join-Path $root "DESIGN.md") $stage -Force
Copy-Item (Join-Path $root "CREDITS.md") $stage -Force
Copy-Item (Join-Path $root "LICENSE") $stage -Force
Copy-Item (Join-Path $root "assets") (Join-Path $stage "assets") -Recurse -Force

# Sentinel file activating zero-registry portable storage beside halcyon.exe
Set-Content -Path (Join-Path $stage "portable.flag") -Value "portable=true" -Encoding utf8

# One-click emergency Windows 11 restore helper script
Set-Content -Path (Join-Path $stage "EMERGENCY-RESTORE-WINDOWS.bat") -Value "@echo off`r`n`"%~dp0halcyon.exe`" --portable panic-restore`r`npause`r`n" -Encoding ascii

Compress-Archive -Path "$stage\*" -DestinationPath $zipOut -CompressionLevel Optimal
Write-Host "Packaged $zipOut successfully."
