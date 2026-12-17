param(
    [switch]$SkipBuild
)

# Builds the native (egui) SiR Latency Monitor release exe and wraps it in an NSIS installer.
# Output: dist-installer\SiR-Latency-Monitor-Setup-<version>.exe

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$crate = Join-Path $repoRoot 'native'

if (-not $SkipBuild) {
    Push-Location $crate
    try {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE." }
    } finally {
        Pop-Location
    }
}

$manifest = Get-Content (Join-Path $crate 'Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw 'Could not read the package version from native\Cargo.toml.'
}
$version = $Matches[1]
$numeric = ($version -split '[-+]')[0]
$parts = @($numeric.Split('.') | ForEach-Object { [int]$_ })
while ($parts.Count -lt 4) { $parts += 0 }
$viVersion = ($parts[0..3] -join '.')

$makensis = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA 'tauri\NSIS-3.13\makensis.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'),
        (Join-Path $env:ProgramFiles 'NSIS\makensis.exe')
    )
    $makensis = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
}
if (-not $makensis) {
    throw 'makensis.exe was not found. Install NSIS 3.'
}

$sourceDirectory = Join-Path $crate 'target\release'
if (-not (Test-Path -LiteralPath (Join-Path $sourceDirectory 'sir-latency-monitor.exe'))) {
    throw 'Missing build output: sir-latency-monitor.exe'
}

$outputDirectory = Join-Path $repoRoot 'dist-installer'
New-Item -ItemType Directory -Force -Path $outputDirectory | Out-Null
$outputFile = Join-Path $outputDirectory "SiR-Latency-Monitor-Setup-$version.exe"

& $makensis /V2 /INPUTCHARSET UTF8 `
    "/DVERSION=$version" `
    "/DVIVERSION=$viVersion" `
    "/DSRCDIR=$sourceDirectory" `
    "/DROOTDIR=$repoRoot" `
    "/DOUTFILE=$outputFile" `
    (Join-Path $repoRoot 'installer\sir-latency-monitor.nsi')
if ($LASTEXITCODE -ne 0) {
    throw "makensis failed with exit code $LASTEXITCODE."
}

# latest.yml in electron-builder's format, read by the in-app updater
# (native/src/updater.rs): version, installer name, size and base64 SHA-512.
$installerName = Split-Path -Leaf $outputFile
$bytes = [System.IO.File]::ReadAllBytes($outputFile)
$sha512 = [Convert]::ToBase64String([System.Security.Cryptography.SHA512]::Create().ComputeHash($bytes))
$releaseDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ss.fffZ")
$latest = @"
version: $version
files:
  - url: $installerName
    sha512: $sha512
    size: $($bytes.Length)
path: $installerName
sha512: $sha512
releaseDate: '$releaseDate'
"@
$latestFile = Join-Path $outputDirectory 'latest.yml'
[System.IO.File]::WriteAllText($latestFile, $latest.Replace("`r`n", "`n") + "`n", (New-Object System.Text.UTF8Encoding $false))

$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $outputFile).Hash
Write-Host "Built $outputFile"
Write-Host "Wrote $latestFile"
Write-Host "SHA-256 $hash"
