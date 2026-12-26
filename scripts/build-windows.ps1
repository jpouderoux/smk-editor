# Build SMK Editor on Windows.
# usage: powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 [-Smoke]
#   -Smoke  open the window once and close it, to check the program
# Prerequisites: scripts\install-deps-windows.ps1
param([switch] $Smoke)
$ErrorActionPreference = 'Stop'
$toolchain = 'stable-x86_64-pc-windows-gnu'
$target = 'x86_64-pc-windows-gnu'
$root = Split-Path -Parent $PSScriptRoot

# GCC: in the PATH, else where winget puts WinLibs (a terminal opened before has the old PATH).
$gxx = 'x86_64-w64-mingw32-g++.exe'
$found = Get-Command $gxx -ErrorAction SilentlyContinue
if ($found) {
    $bin = Split-Path -Parent $found.Source
} else {
    $packages = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.MSVCRT_*\mingw64\bin'
    $file = Get-ChildItem -Path $packages -Filter $gxx -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $file) { throw 'GCC is missing: run scripts\install-deps-windows.ps1 first.' }
    $bin = $file.DirectoryName
}
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:Path = $bin + ';' + $env:Path + ';' + (Join-Path $cargoHome 'bin')
if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) { throw 'Rust is missing: run scripts\install-deps-windows.ps1 first.' }

# As in build-windows-cross.sh: the C++ runtime of the SAT solver goes in the program, no DLL to ship.
$library = & $gxx '-print-file-name=libstdc++.a'
if (-not (Test-Path $library)) { throw "libstdc++.a is missing from the GCC of $bin" }
$env:CXXSTDLIB_x86_64_pc_windows_gnu = 'static=stdc++'
$env:CXXFLAGS_x86_64_pc_windows_gnu = '-m3dnow'
# This form of the flags takes folders with spaces. Its separator is the character 31.
$folder = Split-Path -Parent (Resolve-Path $library).Path
$env:CARGO_ENCODED_RUSTFLAGS = @('-L', "native=$folder", '-C', 'link-arg=-static') -join [char] 31
$env:CARGO_TARGET_DIR = Join-Path $root 'target'

Push-Location $root
try {
    rustup run $toolchain cargo build --release --locked --target $target
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
} finally {
    Pop-Location
}
$release = Join-Path $root "target\$target\release"
$program = Join-Path $release 'smk-editor.exe'
if ($Smoke) {
    $run = Start-Process -FilePath $program -ArgumentList '--smoke-test' -PassThru -Wait
    if ($run.ExitCode -ne 0) { throw "The program stopped with the code $($run.ExitCode)" }
    Write-Host 'smoke test: OK'
}
Write-Host "Program: $program"
if (-not (Test-Path (Join-Path $release 'snes9x2010_libretro.dll'))) {
    Write-Host 'No emulator core: the Test button will ask for one. The cores of RetroArch are found, or put snes9x2010_libretro.dll next to the program.'
}
