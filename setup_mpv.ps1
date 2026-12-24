$ErrorActionPreference = "Stop"

$dest = Join-Path $PSScriptRoot "libmpv-2.dll"
if (Test-Path $dest) {
    Write-Host "libmpv-2.dll already exists at $dest" -ForegroundColor Green
    exit 0
}

# The build RustPlayer is released and tested with. Older builds are eventually removed upstream.
$tested = "20261207"
$api = "https://api.github.com/repos/shinchiro/mpv-winbuild-cmake/releases"
Write-Host "Fetching Windows x64 libmpv-2.dll ($tested)..." -ForegroundColor Cyan
try {
    $rel = Invoke-RestMethod "$api/tags/$tested"
} catch {
    Write-Host "Build $tested is no longer available; using the latest one instead." -ForegroundColor Yellow
    $rel = Invoke-RestMethod "$api/latest"
}
$asset = $rel.assets | Where-Object { $_.name -match '^mpv-dev-x86_64-20.*\.7z$' } | Select-Object -First 1
if (-not $asset) {
    throw "Could not find mpv-dev-x86_64 asset in the shinchiro/mpv-winbuild-cmake release."
}

$tmp = Join-Path $env:TEMP ("rustplayer_mpv_" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tmp -Force | Out-Null
try {
    $archive = Join-Path $tmp "mpv-dev.7z"
    Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $archive
    & C:\Windows\System32\tar.exe -xf $archive -C $tmp "libmpv-2.dll"
    Copy-Item (Join-Path $tmp "libmpv-2.dll") $dest -Force
    Write-Host "Installed: $dest" -ForegroundColor Green
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
