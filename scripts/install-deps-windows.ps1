# Install what is needed to build SMK Editor on Windows 10 or 11 (x64), with winget:
#   - rustup, and the GNU toolchain of Rust
#   - WinLibs: GCC for Windows (C++ compiler, linker, resource compiler)
# usage: powershell -ExecutionPolicy Bypass -File scripts\install-deps-windows.ps1
$ErrorActionPreference = 'Stop'
$toolchain = 'stable-x86_64-pc-windows-gnu'

if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
    throw 'winget is missing: install "App Installer" from the Microsoft Store, then run this script again.'
}

function Install-Package([string] $id) {
    Write-Host "== $id"
    # The list fails when the package is not there.
    winget list --id $id --exact --source winget --accept-source-agreements | Out-Null
    if ($LASTEXITCODE -eq 0) {
        Write-Host 'Already installed.'
        return
    }
    winget install --id $id --exact --source winget --architecture x64 --accept-source-agreements --accept-package-agreements
    if ($LASTEXITCODE -ne 0) { throw "winget could not install $id (code $LASTEXITCODE)" }
}

# A rustup installed without winget is kept.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:Path += ';' + (Join-Path $cargoHome 'bin')
if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) { Install-Package 'Rustlang.Rustup' }
Install-Package 'BrechtSanders.WinLibs.POSIX.MSVCRT'

Write-Host "== $toolchain"
rustup toolchain install $toolchain --profile minimal
if ($LASTEXITCODE -ne 0) { throw 'rustup could not install the GNU toolchain' }

Write-Host ''
Write-Host 'Ready. Next: powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1'
