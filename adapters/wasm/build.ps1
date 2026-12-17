# Optional Windows bootstrap. Use an existing Rust toolchain and a private wasm sysroot.
param(
    [string]$Toolchain = (Join-Path $env:USERPROFILE '.rustup\toolchains\1.98.0-x86_64-pc-windows-msvc'),
    [switch]$Offline,
    [switch]$Native
)
$ErrorActionPreference = 'Stop'
$tools = Join-Path $PSScriptRoot '.tools'
$target = Join-Path $PSScriptRoot 'target'
$compiler = Join-Path $Toolchain 'bin\rustc.exe'
$cargo = Join-Path $Toolchain 'bin\cargo.exe'
$linker = Join-Path $Toolchain 'lib\rustlib\x86_64-pc-windows-msvc\bin\rust-lld.exe'
if (!(Test-Path $compiler) -or !(Test-Path $cargo) -or !(Test-Path $linker)) {
    throw 'Specify -Toolchain pointing to an existing Rust 1.98.0 x86_64-pc-windows-msvc installation.'
}
if ((& $compiler --version) -notmatch '^rustc 1\.98\.0 ') { throw 'Expected Rust 1.98.0' }
$package = 'rust-std-1.98.0-wasm32-unknown-unknown'
$archive = Join-Path $tools "$package.tar.xz"
$sysroot = Join-Path $tools "$package\rust-std-wasm32-unknown-unknown"
# rustup channel manifest for 2026-08-20, pkg.rust-std.target.wasm32-unknown-unknown.xz_hash
$sha256 = '3bb537c09555b96020a38a3a8810c38908b194eff3c2cb6184a45dda5c6828de'
New-Item -ItemType Directory -Path $tools -Force | Out-Null
if (!(Test-Path -LiteralPath $archive)) {
    if ($Offline) { throw 'Missing the verified Rust standard library archive in .tools' }
    Invoke-WebRequest -Uri "https://static.rust-lang.org/dist/2026-08-20/$package.tar.xz" -OutFile $archive -TimeoutSec 120
}
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $sha256) { throw 'Rust std checksum mismatch' }
tar.exe -xJf $archive -C $tools
if ($LASTEXITCODE -ne 0) { throw 'Cannot extract the Rust standard library' }

# Cargo applies encoded flags only to the explicit WASM target. Preserve spaces in paths.
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustFlags = @("--sysroot=$sysroot")
foreach ($entry in @(
    @($env:USERPROFILE, 'host'), @($cargoHome, 'cargo'), @($Toolchain, 'rust'),
    @($repo, 'guidekit'), @($sysroot, 'std')
)) {
    $path = $entry[0]
    $rustFlags += "--remap-path-prefix=$path=$($entry[1])"
    $rustFlags += "--remap-path-prefix=$($path.Replace('\', '/'))=$($entry[1])"
}
$before = @{}
$settings = @{
    RUSTC = $compiler
    CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_LINKER = $linker
    CARGO_ENCODED_RUSTFLAGS = $rustFlags -join [char]31
}
try {
    foreach ($name in $settings.Keys) {
        $before[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
        [Environment]::SetEnvironmentVariable($name, $settings[$name], 'Process')
    }
    $flags = @('build', '--locked')
    if ($Offline) { $flags += '--offline' }
    vx cargo @flags --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml') --target-dir $target --release --target wasm32-unknown-unknown
    if ($LASTEXITCODE -ne 0) { throw 'WASM compilation failed' }
    if ($Native) {
        [Environment]::SetEnvironmentVariable("CARGO_ENCODED_RUSTFLAGS", $before["CARGO_ENCODED_RUSTFLAGS"], "Process")
        vx cargo @flags --manifest-path (Join-Path $PSScriptRoot '..\..\Cargo.toml') --target-dir (Join-Path $target 'native')
        if ($LASTEXITCODE -ne 0) { throw 'Native compilation failed' }
    }
} finally {
    foreach ($name in $before.Keys) { [Environment]::SetEnvironmentVariable($name, $before[$name], 'Process') }
}
