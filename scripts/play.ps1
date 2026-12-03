# Starts the title with the settings this fork is played with (README.md, "How to run it").
# It runs as the Series S, at 1280x720.
#   scripts\play.ps1 -Exe <path of your own copy's executable>
# -Safe         without the newer, faster ways (the first thing to try when something is wrong)
# -RayTracing   the title's own ray-traced indirect light: lit interiors, about a third slower
# -Build        target\diag (the default, the build all measurements are of) or target\release
# -More         other settings: -More @{RAFX_PANEL='1'}
# Device-removed data keeps page faults only (RAFX_D3D12_DRED=faults): the runtime's breadcrumbs
# after every command (=light) cost an RTX 2080 Ti about 37 ms of card time a frame. For a device
# loss: -More @{RAFX_D3D12_DRED='light'}
# Run it from a normal window, not as administrator: the driver then keeps its shader cache elsewhere.
# These are the settings docs\findings.md was measured with. scripts\play-nvidia.ps1 and rafx.exe play set
# more since (the heaps' records at the submit, write-combined copies left on the card, the texture pool's): to
# compare with those, pass them with -More.
param(
    [Parameter(Mandatory)][string]$Exe,
    [switch]$Safe,
    [switch]$RayTracing,
    [ValidateSet('diag', 'release')][string]$Build = 'diag',
    [hashtable]$More = @{}
)
$settings = @{
    RAFX_TEXTURE_NO_WAIT = '1'; RAFX_RELAY = '2'; RAFX_WIDE_BACK = '1'; RAFX_CARD_REHASH_RUNS = '1'
    RAFX_JOIN_COPIES = '1'; RAFX_INDIRECT_WINDOW = '1'; RAFX_RELAY_COPY = '1'; RAFX_CARD_STEPS = '2'
    RAFX_INDIRECT_BATCH = '2'; RAFX_MAP_THREADS = '1'; RAFX_TITLE_PRIORITIES = '0'; RAFX_CARD_AWAKE = '0'
    RAFX_SHOW_AFTER = '1'; RAFX_AMBIENT = '0.8'; RAFX_D3D12_DRED = 'faults'; RAFX_SKIP_PIPELINES = 'none'
    RAFX_DISPLAY_MODE = '1280x720'
}
if ($Safe) {
    $settings.RAFX_UNDER_WIDE = '0'; $settings.RAFX_LAND_ECHO = '0'
} else {
    $settings.RAFX_THIN = '1'; $settings.RAFX_JOIN_PARTS = '8'; $settings.RAFX_UPLOAD_AHEAD = '1'
}
if ($RayTracing) { $settings.RAFX_BVH_BUILDER = '1' }
foreach ($k in $More.Keys) { $settings[$k] = $More[$k] }

$rafx = Join-Path $PSScriptRoot "..\target\$Build\rafx.exe"
if (-not (Test-Path $rafx)) { Write-Host "No $rafx. Build it first (README.md)."; exit 1 }
if (-not (Test-Path $Exe)) { Write-Host "No $Exe."; exit 1 }
# (Other settings left over in this window go; where your files are, and which card, stay: the launcher's KEPT,
# apps\rafx\src\play.rs. Without RAFX_HOME here the files went to %LOCALAPPDATA%, #751.)
$paths = 'RAFX_MENU_PAD', 'RAFX_HOME', 'RAFX_ADAPTER', 'RAFX_CONFIG', 'RAFX_GAME_DIR', 'RAFX_CACHE_DIR', 'RAFX_DATA_DIR', 'RAFX_STREAMLINE_DIR', 'RAFX_FIDELITYFX_DIR', 'RAFX_LOG'
Get-ChildItem Env:RAFX_* | Where-Object { $_.Name -notin $paths } | ForEach-Object { Remove-Item "Env:$($_.Name)" }
foreach ($k in $settings.Keys) { Set-Item "Env:$k" $settings[$k] }
$Exe = (Resolve-Path $Exe).Path
Push-Location (Join-Path $PSScriptRoot '..')   # rafx.toml is looked for here
try { & $rafx run $Exe --console series-s --execute } finally { Pop-Location }
exit $LASTEXITCODE
