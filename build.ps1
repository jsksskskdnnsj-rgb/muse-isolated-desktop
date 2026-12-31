param(
    [string]$OutDir = (Join-Path $PSScriptRoot 'dist'),
    [switch]$DebugBuild
)

$ErrorActionPreference = 'Stop'

$env:RUSTUP_HOME = 'G:\rustup'
$env:CARGO_HOME = 'G:\cargo'
$env:Path = "G:\cargo\bin;$env:Path"

Push-Location $PSScriptRoot
try {
    $argsList = @('build', '--target', 'x86_64-pc-windows-gnu')
    if (-not $DebugBuild) {
        $argsList += '--release'
    }
    & cargo @argsList
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    $profileDir = if ($DebugBuild) { 'debug' } else { 'release' }
    $built = Join-Path $PSScriptRoot "target\x86_64-pc-windows-gnu\$profileDir\PipDesktop.exe"
    if (-not (Test-Path $built)) {
        throw "Built binary not found: $built"
    }

    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $dest = Join-Path $OutDir 'PipDesktop.exe'
    try {
        Copy-Item -Path $built -Destination $dest -Force -ErrorAction Stop
        Write-Host "Built: $dest ($((Get-Item $dest).Length) bytes)"
    }
    catch {
        Write-Host "Target locked: $dest. Attempting safe rename fallback..."
        $prev = Join-Path $OutDir 'PipDesktop.prev.exe'
        try {
            if (Test-Path $prev) {
                Remove-Item -Path $prev -Force -ErrorAction SilentlyContinue
            }
            if (Test-Path $dest) {
                Move-Item -Path $dest -Destination $prev -Force -ErrorAction Stop
            }
            Copy-Item -Path $built -Destination $dest -Force -ErrorAction Stop
            Write-Host "Built (moved locked prev to $prev): $dest ($((Get-Item $dest).Length) bytes)"
        }
        catch {
            throw "Both $dest and $prev are locked by running PipDesktop.exe processes. Close them and re-run build.ps1."
        }
    }
}
finally {
    Pop-Location
}
