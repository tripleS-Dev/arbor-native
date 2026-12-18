# Optional Windows integration suite. All writes use a new isolated library.
[CmdletBinding()]
param(
    [string] $BinaryDirectory = 'dist',
    [string] $Python = '',
    [switch] $SkipWeb,
    [switch] $Screens
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$oldQa = $env:ARBOR_LIVE_QA
$oldTmp = $env:TMP
$oldTemp = $env:TEMP
Push-Location -LiteralPath $root
try {
    $bin = (Resolve-Path -LiteralPath $BinaryDirectory).Path
    $app = Join-Path $bin 'ARBOR.exe'
    if (-not (Test-Path -LiteralPath $app)) { $app = Join-Path $bin 'arbor-native.exe' }
    $cli = (Resolve-Path -LiteralPath (Join-Path $bin 'arbor-cli.exe')).Path
    if (-not $Python) {
        $venv = Join-Path $root '..\.venv\Scripts\python.exe'
        if (Test-Path -LiteralPath $venv) { $Python = $venv }
        else { $Python = 'python' }
    }
    $out = Join-Path $root ('qa-output\windows-' + [guid]::NewGuid().ToString('N').Substring(0, 10))
    $env:TEMP = Join-Path $out 'tmp'
    $env:TMP = $env:TEMP
    New-Item -ItemType Directory -Path $env:TEMP -Force | Out-Null
    Write-Output "QA directory: $out"

    function Invoke-ArborCheck([string] $script, [string[]] $extra = @()) {
        & $Python -B -X utf8 (Join-Path $PSScriptRoot $script) $cli @extra
        if ($LASTEXITCODE -ne 0) { throw "Failed: $script" }
    }
    function Invoke-ArborWindow([string] $scene, [string] $peer = '', [int] $width = 1440, [int] $height = 864) {
        $dir = Join-Path $out $scene
        $env:ARBOR_LIVE_QA = $dir
        $arguments = @('--qa', ('"' + $dir + '"'), $scene, $width, $height)
        $p = Start-Process -FilePath $app -WindowStyle Hidden -PassThru -ArgumentList $arguments
        try {
            if ($peer) { Invoke-ArborCheck $peer }
        } finally {
            if (-not $p.WaitForExit(45000)) { throw "Timed out: $scene (PID $($p.Id))" }
        }
        $log = Join-Path $dir 'gui.log'
        if (Test-Path -LiteralPath $log) { throw (Get-Content -LiteralPath $log -Raw -Encoding utf8) }
        $png = Join-Path $dir ($scene + '.png')
        if ($p.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $png)) { throw "No UI capture: $scene" }
        if ($scene -eq 'files' -and -not (Test-Path -LiteralPath (Join-Path $dir 'files-ok.json'))) {
            throw 'Native save verification did not complete.'
        }
        if ($scene -eq 'history-restore' -and -not (Test-Path -LiteralPath (Join-Path $dir 'restored.txt'))) {
            throw 'Restoring an intermediate edit from a different library failed.'
        }
        if ($scene -eq 'figure' -and -not (Test-Path -LiteralPath (Join-Path $dir 'figure-ok.txt'))) {
            throw 'SVG edit and placement verification did not complete.'
        }
        if ($scene -eq 'controls') {
            $cases = @(Get-Content -LiteralPath (Join-Path $dir 'controls.jsonl') -Encoding utf8 |
                ForEach-Object { ConvertFrom-Json -InputObject $_ })
            $failed = @($cases | Where-Object { -not $_.ok })
            if ($cases.Count -ne 21 -or $failed.Count -gt 0) {
                throw "Native control checks: $($cases.Count)/21, failures: $($failed.test -join ', ')"
            }
            if (-not (Test-Path -LiteralPath (Join-Path $dir 'child-window.png'))) {
                throw 'Ctrl+N did not open a second window.'
            }
        }
        Write-Output "Window OK: $scene"
    }

    Invoke-ArborCheck 'check_mcp.py'
    Invoke-ArborCheck 'check_visual_mcp.py'
    # A stale environment override must not cause Windows to load a Vulkan ICD.
    $oldBackend = $env:WGPU_BACKEND
    $oldSoftware = $env:ARBOR_SOFTWARE_RENDERING
    try {
        $env:WGPU_BACKEND = 'vulkan'
        $env:ARBOR_SOFTWARE_RENDERING = $null
        Invoke-ArborWindow 'graphics'
        $device = Get-Content -LiteralPath (Join-Path $out 'graphics/renderer.txt') -Raw
        if ($device -notmatch '^Dx12 ') { throw "Unexpected renderer: $device" }
        Write-Output "Default device: $device"
        $env:ARBOR_SOFTWARE_RENDERING = '1'
        Invoke-ArborWindow 'software'
        $device = Get-Content -LiteralPath (Join-Path $out 'software/renderer.txt') -Raw
        if ($device -notmatch '^Dx12 Cpu ') { throw "Unexpected software renderer: $device" }
        Write-Output "Software device: $device"
    } finally {
        $env:WGPU_BACKEND = $oldBackend
        $env:ARBOR_SOFTWARE_RENDERING = $oldSoftware
    }
    Invoke-ArborWindow 'controls'
    Invoke-ArborWindow 'files'
    Invoke-ArborWindow 'history-restore'
    Invoke-ArborWindow 'figure'
    if (-not $SkipWeb) { Invoke-ArborCheck 'check_web.py' @((Join-Path $out 'files')) }
    Invoke-ArborWindow 'live' 'check_live.py'
    Invoke-ArborWindow 'live-fields' 'check_collaboration.py'
    if ($Screens) {
        foreach ($scene in @('editor', 'question', 'dark', 'equation', 'fit', 'library', 'templates', 'batch', 'mcp')) {
            Invoke-ArborWindow $scene
        }
        Invoke-ArborWindow 'minimum' '' 920 560
    }
    Write-Output 'All Windows checks passed.'
} finally {
    $env:ARBOR_LIVE_QA = $oldQa
    $env:TEMP = $oldTemp
    $env:TMP = $oldTmp
    Pop-Location
}
