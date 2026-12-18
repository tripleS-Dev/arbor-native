# Requires Rust MSVC, the Windows SDK and Python 3.10+ (packaging only).
[CmdletBinding()]
param(
    [switch] $Offline,
    [switch] $BinariesOnly,
    [switch] $Msix,
    [string] $StoreIdentity,
    [string] $MsixVersion,
    [string] $Python = 'python',
    [string[]] $MathSamples
)

$ErrorActionPreference = 'Stop'
if ($BinariesOnly -and $Msix) { throw 'Select either -BinariesOnly or -Msix.' }
if (($StoreIdentity -or $MsixVersion) -and -not $Msix) { throw 'Specify -Msix.' }
if ($StoreIdentity) { $StoreIdentity = (Resolve-Path -LiteralPath $StoreIdentity).Path }
$samplePaths = foreach ($path in $MathSamples) {
    (Resolve-Path -LiteralPath $path -ErrorAction Stop).Path
}
$root = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $root
try {
    if (Test-Path -LiteralPath '.build\rustup\toolchains\stable-x86_64-pc-windows-msvc') {
        . (Join-Path $PSScriptRoot 'env.ps1')
    }
    if ((& rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc') {
        throw 'Use stable Rust for x86_64-pc-windows-msvc.'
    }
    $build = @('build', '--release', '--locked', '--bins')
    if ($Msix) { $build += @('--example', 'msix_assets') }
    if ($Offline) { $build += '--offline' }
    & cargo @build
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }
    # Test the same locked release profile before replacing any ZIP or MSIX.
    if (-not $BinariesOnly -or $samplePaths) {
        $checks = @('test', '--release', '--locked', '--test', 'math_compat', '--test', 'engine')
        if ($Offline) { $checks += '--offline' }
        $previousSamples = $env:ARBOR_MATH_SAMPLES
        try {
            if ($samplePaths) {
                $env:ARBOR_MATH_SAMPLES = $samplePaths -join [IO.Path]::PathSeparator
            }
            & cargo @checks -- --show-output
            if ($LASTEXITCODE -ne 0) { throw 'Math or page layout verification failed.' }
        } finally {
            $env:ARBOR_MATH_SAMPLES = $previousSamples
        }
    }
    if ($Msix) {
        $options = @()
        if ($StoreIdentity) { $options += @('--identity', $StoreIdentity) }
        if ($MsixVersion) { $options += @('--version', $MsixVersion) }
        & $Python -B -X utf8 (Join-Path $PSScriptRoot 'package_msix.py') @options
        if ($LASTEXITCODE -ne 0) { throw 'MSIX packaging failed.' }
    } elseif (-not $BinariesOnly) {
        & $Python -B -X utf8 (Join-Path $PSScriptRoot 'package_windows.py')
        if ($LASTEXITCODE -ne 0) { throw 'Packaging failed.' }
    }
} finally {
    Pop-Location
}
