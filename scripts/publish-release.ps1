param(
    [Parameter(Mandatory)][string]$Tag,
    [Parameter(Mandatory)][string]$Version
)
$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '..'
$validated = & (Join-Path $PSScriptRoot 'get-release-version.ps1') -Tag $Tag
if ($Version -ne $validated) { throw 'The supplied version does not match the tag.' }
$installerName = "FileSign-Setup-$Version-x64.exe"
$installer = Join-Path $root "release\$installerName"
$sums = Join-Path $root 'release\SHA256SUMS.txt'
$notes = Join-Path $root 'release-notes.md'
foreach ($file in @($installer, $sums, $notes)) {
    if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing release file $file" }
}
$expectedHash = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash
$expectedLine = "$expectedHash  $installerName"
if ((Get-Content -LiteralPath $sums -Raw).Trim() -ne $expectedLine) {
    throw 'The installer checksum does not match SHA256SUMS.txt.'
}
$ErrorActionPreference = 'Continue'
$existing = & gh release view $Tag --json isDraft,assets 2>$null
$exists = $LASTEXITCODE -eq 0
$ErrorActionPreference = 'Stop'
if ($exists) {
    $release = $existing | ConvertFrom-Json
    if (!$release.isDraft) {
        foreach ($name in @($installerName, 'SHA256SUMS.txt')) {
            if ($name -notin $release.assets.name) { throw "Published release $Tag is missing $name." }
        }
        Write-Output "Release $Tag is already published. Existing files are preserved."
        return
    }
    & gh release upload $Tag $installer $sums --clobber
    if ($LASTEXITCODE -ne 0) { throw 'Release upload failed.' }
    & gh release edit $Tag --draft=false --title "FileSign $Version" --notes-file $notes --verify-tag
} else {
    # GitHub CLI uploads assets through a draft before publishing the release.
    & gh release create $Tag $installer $sums --verify-tag --title "FileSign $Version" --notes-file $notes
}
if ($LASTEXITCODE -ne 0) { throw 'Release publication failed.' }
