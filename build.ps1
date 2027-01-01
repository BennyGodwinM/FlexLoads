# FlexLoads build script (Rust).
#   .\build.ps1             release build of the workbench and CLI into .\dist
#   .\build.ps1 -Test       also run the validation suite
#   .\build.ps1 -CoreOnly   build and test the solver + CLI only (fast)
#   .\build.ps1 -Installer  also build .\dist\FlexLoads-<version>-setup.exe (implies -Test)
# Requires the Rust toolchain (https://rustup.rs). The GNU toolchain needs no Visual Studio.
param([switch]$Test, [switch]$CoreOnly, [switch]$Installer)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'cargo not found. Install Rust from https://rustup.rs first.' }
if ($Installer -and $CoreOnly) { throw '-Installer needs the workbench; do not combine it with -CoreOnly.' }
if ($Installer) { $Test = $true }

# The project is built and tested with the GNU toolchain. Where it is installed, use it for
# this build without changing the machine's default toolchain.
if (-not $env:RUSTUP_TOOLCHAIN -and (Get-Command rustup -ErrorAction SilentlyContinue)) {
    $gnu = rustup toolchain list | Where-Object { $_ -match '^stable-x86_64-pc-windows-gnu(\s|$)' }
    if ($gnu) { $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu' }
}

# The GNU toolchain bundles the MinGW linker tools (gcc, ld, dlltool) but does not put them on
# PATH; the Windows API bindings used by the GUI need dlltool at build time.
$selfContained = Join-Path (rustc --print sysroot).Trim() 'lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained'
if (Test-Path (Join-Path $selfContained 'dlltool.exe')) {
    $env:PATH = "$selfContained;$env:PATH"
    # With the bundled gcc on PATH, rustc can mistake it for a full MinGW install and then fail
    # to find the startup objects and libraries (as on GitHub runners). Link with the bundled ones.
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS = '-Clink-self-contained=yes'
}

# Keep the (large) build cache out of the project folder unless the caller chose a location.
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'flexloads-target' }
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null

$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value

# Every program carries the product name and the version being built in its version details
# (Properties > Details in Explorer). Code signing services require both on each signed file.
function Assert-VersionDetails([string]$Path) {
    $info = (Get-Item $Path).VersionInfo
    if ($info.ProductName -ne 'FlexLoads' -or $info.ProductVersion -ne $version -or $info.FileVersion -ne $version) {
        throw "$Path has the wrong version details: product '$($info.ProductName)', product version '$($info.ProductVersion)', file version '$($info.FileVersion)'; expected FlexLoads $version."
    }
}

Push-Location $root
try {
    $packages = @('-p', 'flexloads-cli')
    if (-not $CoreOnly) { $packages += @('-p', 'flexloads-app') }
    cargo build --release --locked @packages
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    $bin = Join-Path $env:CARGO_TARGET_DIR 'release'
    $cli = Join-Path $dist 'flexloads-cli.exe'
    Copy-Item (Join-Path $bin 'flexloads-cli.exe') $dist -Force
    Assert-VersionDetails $cli
    if (-not $CoreOnly) {
        Copy-Item (Join-Path $bin 'FlexLoads.exe') $dist -Force
        Assert-VersionDetails (Join-Path $dist 'FlexLoads.exe')
    }
    if ($Test) {
        & $cli selftest
        if ($LASTEXITCODE -ne 0) { throw 'Validation suite reported failures.' }
    }
    if ($Installer) {
        # Stage exactly what gets installed, then compile it into the installer.
        $stage = Join-Path $env:CARGO_TARGET_DIR 'payload'
        if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
        New-Item -ItemType Directory -Force (Join-Path $stage 'docs\markdown') | Out-Null
        Copy-Item (Join-Path $dist 'FlexLoads.exe'), $cli $stage
        Copy-Item (Join-Path $root 'LICENSE') (Join-Path $stage 'LICENSE.txt')
        & $cli examples (Join-Path $stage 'examples') | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'Writing the example projects failed.' }
        & $cli docs (Join-Path $root 'docs') (Join-Path $stage 'docs') | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'Building the guide failed.' }
        Copy-Item (Join-Path $root 'docs\*.md') (Join-Path $stage 'docs\markdown')
        # The uninstaller is the same program built without a payload, so it stays small.
        Remove-Item Env:FLEXLOADS_PAYLOAD -ErrorAction SilentlyContinue
        cargo build --release --locked -p flexloads-setup
        if ($LASTEXITCODE -ne 0) { throw "cargo build of the uninstaller failed ($LASTEXITCODE)" }
        Copy-Item (Join-Path $bin 'flexloads-setup.exe') (Join-Path $stage 'uninstall.exe')
        Assert-VersionDetails (Join-Path $stage 'uninstall.exe')
        $env:FLEXLOADS_PAYLOAD = $stage
        cargo build --release --locked -p flexloads-setup
        if ($LASTEXITCODE -ne 0) { throw "cargo build of the installer failed ($LASTEXITCODE)" }
        # The update check looks for a release asset whose name contains "setup" and ends in ".exe".
        $setup = Join-Path $dist "FlexLoads-$version-setup.exe"
        Copy-Item (Join-Path $bin 'flexloads-setup.exe') $setup -Force
        Assert-VersionDetails $setup
        Write-Host ("Installer: {0} ({1:N1} MB)" -f $setup, ((Get-Item $setup).Length / 1MB))
    }
} finally { Pop-Location }
Write-Host "Build complete: $dist"
