$ErrorActionPreference = "Stop"
$cargoBin = "$env:USERPROFILE\.cargo\bin"
$mingwBin = (Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\MartinStorsjo.LLVM-MinGW.UCRT*" -Recurse -Filter "dlltool.exe" | Select-Object -First 1).DirectoryName
$env:PATH = "$cargoBin;$mingwBin;$env:PATH"
# Keep local folder names (and the Windows user name) out of the published exe
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE\.cargo=cargo --remap-path-prefix=$env:USERPROFILE\.rustup=rustup --remap-path-prefix=$PSScriptRoot=RustPlayer"

Push-Location $PSScriptRoot
try {
    cargo build --release
    Copy-Item "target\release\RustPlayer.exe" "RustPlayer.exe" -Force
    Write-Host ""
    Write-Host "Build succeeded: $PSScriptRoot\RustPlayer.exe" -ForegroundColor Green
} finally {
    Pop-Location
}
