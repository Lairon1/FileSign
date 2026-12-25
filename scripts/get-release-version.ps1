param([Parameter(Mandatory)][string]$Tag)
$ErrorActionPreference = 'Stop'
if ($Tag -notmatch '^v(?<version>(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*))$') {
    throw 'Release tags must use the form vMAJOR.MINOR.PATCH, for example v0.3.0.'
}
$version = $Matches.version
$root = Join-Path $PSScriptRoot '..'
function Get-FileSignCargoVersion([string]$RelativePath) {
    $text = Get-Content -LiteralPath (Join-Path $root $RelativePath) -Raw
    $package = [regex]::Match($text, '(?ms)^\[package\]\s*\r?\n(?<body>.*?)(?=^\[|\z)')
    $match = [regex]::Match($package.Groups['body'].Value, '(?m)^version\s*=\s*"(?<value>[^"]+)"\s*$')
    if (!$match.Success) { throw "Cannot find the package version in $RelativePath" }
    return $match.Groups['value'].Value
}
$inno = Get-Content -LiteralPath (Join-Path $root 'packaging\FileSign.iss') -Raw
$innoVersion = [regex]::Match($inno, '(?m)^#define AppVersion "(?<value>[^"]+)"\s*$')
$innoInfo = [regex]::Match($inno, '(?m)^VersionInfoVersion=(?<value>[^\r\n]+)')
[xml]$manifest = Get-Content -LiteralPath (Join-Path $root 'packaging\AppxManifest.xml') -Raw
$versions = [ordered]@{
    'Cargo.toml' = Get-FileSignCargoVersion 'Cargo.toml'
    'shell/Cargo.toml' = Get-FileSignCargoVersion 'shell\Cargo.toml'
    'Inno Setup AppVersion' = $innoVersion.Groups['value'].Value
    'Inno Setup VersionInfoVersion' = $innoInfo.Groups['value'].Value.Trim()
    'MSIX Identity Version' = $manifest.Package.Identity.Version
}
foreach ($entry in $versions.GetEnumerator()) {
    $expected = if ($entry.Key -in @('Inno Setup VersionInfoVersion', 'MSIX Identity Version')) { "$version.0" } else { $version }
    if ($entry.Value -ne $expected) {
        throw "$($entry.Key) is '$($entry.Value)' but tag '$Tag' requires '$expected'."
    }
}
Write-Output $version
