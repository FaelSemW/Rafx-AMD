$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
cargo build --release --locked -p rafx --features next-amd
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$stage = Join-Path $PSScriptRoot ("target\bundle-amd-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $stage -Force | Out-Null
Copy-Item "target\release\rafx.exe" (Join-Path $stage "rafx-amd.exe")
Copy-Item "target\shader-replace", "sdk\fsr" $stage -Recurse
Copy-Item "sdk\sdl\SDL3.dll" $stage
foreach ($dll in "msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll") {
    $from = Join-Path $env:SystemRoot "System32\$dll"
    if (Test-Path $from) { Copy-Item $from $stage }
}
$previous = $env:RAFX_RUNTIME_DIR
try {
    $env:RAFX_RUNTIME_DIR = $stage
    cargo build --release --locked -p rafx-launcher
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    $env:RAFX_RUNTIME_DIR = $previous
}
New-Item -ItemType Directory -Path "dist" -Force | Out-Null
Copy-Item "target\release\rafx-launcher.exe" "dist\RAFx-AMD.exe"
Get-FileHash "dist\RAFx-AMD.exe"
