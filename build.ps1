# FlexLoads build script (Rust).
#   .\build.ps1            release build of the workbench and CLI into .\dist
#   .\build.ps1 -Test      also run the validation suite
#   .\build.ps1 -CoreOnly  build and test the solver + CLI only (fast)
# Requires the Rust toolchain (https://rustup.rs). The GNU toolchain needs no Visual Studio.
param([switch]$Test, [switch]$CoreOnly)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'cargo not found. Install Rust from https://rustup.rs first.' }

# The GNU toolchain bundles the MinGW linker tools (gcc, ld, dlltool) but does not put them on
# PATH; the Windows API bindings used by the GUI need dlltool at build time.
$selfContained = Join-Path (rustc --print sysroot).Trim() 'lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained'
if (Test-Path (Join-Path $selfContained 'dlltool.exe')) { $env:PATH = "$selfContained;$env:PATH" }

# Keep the (large) build cache out of the project folder unless the caller chose a location.
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'flexloads-target' }
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null

Push-Location $root
try {
    $packages = @('-p', 'flexloads-cli')
    if (-not $CoreOnly) { $packages += @('-p', 'flexloads-app') }
    cargo build --release @packages
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    $bin = Join-Path $env:CARGO_TARGET_DIR 'release'
    Copy-Item (Join-Path $bin 'flexloads-cli.exe') $dist -Force
    if (-not $CoreOnly) { Copy-Item (Join-Path $bin 'FlexLoads.exe') $dist -Force }
    if ($Test) {
        & (Join-Path $dist 'flexloads-cli.exe') selftest
        if ($LASTEXITCODE -ne 0) { throw 'Validation suite reported failures.' }
    }
} finally { Pop-Location }
Write-Host "Build complete: $dist"
