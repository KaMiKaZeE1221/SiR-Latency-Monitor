param(
    [switch]$SkipBuild,
    [string]$Repository = 'KaMiKaZeE1221/SiR-Latency-Monitor'
)

# Builds the installer and latest.yml, then publishes a GitHub release with the
# GitHub CLI (gh). The in-app updater reads latest.yml from the newest release,
# so every release must include both files.
# Release notes come from this version's section in CHANGELOG.md.

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

$build = Join-Path $PSScriptRoot 'build-native-installer.ps1'
if ($SkipBuild) { & $build -SkipBuild } else { & $build }

$manifest = Get-Content (Join-Path $repoRoot 'native\Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw 'Could not read the version.' }
$version = $Matches[1]
$installer = Join-Path $repoRoot "dist-installer\SiR-Latency-Monitor-Setup-$version.exe"
$latest = Join-Path $repoRoot 'dist-installer\latest.yml'
foreach ($file in @($installer, $latest)) {
    if (-not (Test-Path -LiteralPath $file)) { throw "Missing $file" }
}

# Notes: the CHANGELOG section for this version, up to the next "## " heading.
$changelog = [System.IO.File]::ReadAllText((Join-Path $repoRoot 'CHANGELOG.md'), [System.Text.Encoding]::UTF8)
$pattern = "(?ms)^## \[?$([regex]::Escape($version))\]?[^\n]*\n(.*?)(?=^## |\z)"
$notes = if ($changelog -match $pattern) { $Matches[1].Trim() } else { "SiR Latency Monitor $version" }
$notesFile = Join-Path ([System.IO.Path]::GetTempPath()) "sir-latency-notes-$version.md"
[System.IO.File]::WriteAllText($notesFile, $notes, (New-Object System.Text.UTF8Encoding $false))

$tag = "V${version}_Release"
& gh release create $tag $installer $latest --repo $Repository --title "V$version" --notes-file $notesFile --latest
if ($LASTEXITCODE -ne 0) { throw "gh release create failed with exit code $LASTEXITCODE." }
Remove-Item -LiteralPath $notesFile -ErrorAction SilentlyContinue
Write-Host "Published $tag to https://github.com/$Repository/releases/tag/$tag"
