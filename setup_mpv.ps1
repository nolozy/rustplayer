$ErrorActionPreference = "Stop"

$dest = Join-Path $PSScriptRoot "libmpv-2.dll"

# libmpv needs vulkan-1.dll. It normally comes with the graphics driver; this copy is shipped for PCs without one.
$vkVersion = "1.4.357.0"
$vkHash = "cd862090370454630b31b174e3d4eb474fda38ea034998d1fe1767b0c99a8696"
$vkDir = Join-Path $PSScriptRoot "vulkan"
$vkDll = Join-Path $vkDir "vulkan-1.dll"
if (-not (Test-Path $vkDll)) {
    Write-Host "Fetching the Vulkan runtime ($vkVersion)..." -ForegroundColor Cyan
    $vkTmp = Join-Path $env:TEMP ("rustplayer_vk_" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path $vkTmp -Force | Out-Null
    try {
        $name = "VulkanRT-X64-$vkVersion-Components"
        Invoke-WebRequest -UseBasicParsing -Uri "https://sdk.lunarg.com/sdk/download/$vkVersion/windows/$name.zip" -OutFile "$vkTmp\vk.zip"
        Expand-Archive "$vkTmp\vk.zip" $vkTmp
        $found = "$vkTmp\$name\x64\vulkan-1.dll"
        if ((Get-FileHash $found).Hash -ne $vkHash) { throw "vulkan-1.dll does not have the expected SHA-256." }
        New-Item -ItemType Directory -Path $vkDir -Force | Out-Null
        Copy-Item "$vkTmp\$name\VulkanRT-License.txt" $vkDir -Force
        Copy-Item $found $vkDll -Force
        Write-Host "Installed: $vkDll" -ForegroundColor Green
    } finally {
        Remove-Item $vkTmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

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
