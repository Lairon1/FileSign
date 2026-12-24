param([string]$InnoCompiler)
$ErrorActionPreference='Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    & cargo test --workspace --locked
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
    & cargo build --release --workspace --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
    $kit = Get-ChildItem -LiteralPath 'C:\Program Files (x86)\Windows Kits\10\bin' -Directory |
        Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'x64\makeappx.exe') } |
        Sort-Object Name -Descending | Select-Object -First 1
    if (!$kit) { throw 'Install Windows SDK (MakeAppx)' }
    $stage = Join-Path (Get-Location) 'work\msix'
    New-Item -ItemType Directory -Force -Path $stage,(Join-Path $stage 'Assets'),'dist' | Out-Null
    Copy-Item -LiteralPath 'packaging\AppxManifest.xml' -Destination (Join-Path $stage 'AppxManifest.xml')
    Copy-Item -LiteralPath 'target\release\filesign.exe','target\release\filesign_shell.dll','assets\filesign.ico' -Destination $stage
    Copy-Item -Path 'assets\logo-*.png' -Destination (Join-Path $stage 'Assets')
    & (Join-Path $kit.FullName 'x64\makeappx.exe') pack /d $stage /p 'dist\FileSign.msix' /o
    if ($LASTEXITCODE -ne 0) { throw 'MSIX validation failed' }
    if (!$InnoCompiler) {
        $InnoCompiler = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
        if (!$InnoCompiler) {
            $InnoCompiler = @('C:\Program Files\Inno Setup 7\ISCC.exe','C:\Program Files (x86)\Inno Setup 6\ISCC.exe') |
                Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
        }
    }
    if (!$InnoCompiler) { throw 'Provide -InnoCompiler with the path to ISCC.exe' }
    & $InnoCompiler 'packaging\FileSign.iss'
    if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
    $version = (Get-Content 'packaging/FileSign.iss' | Select-String '^#define AppVersion "([^"]+)"').Matches[0].Groups[1].Value
    Get-FileHash -LiteralPath "dist\FileSign-Setup-$version-x64.exe",'dist\FileSign.msix' -Algorithm SHA256 |
        ForEach-Object { '{0}  {1}' -f $_.Hash,(Split-Path -Leaf $_.Path) } |
        Set-Content -LiteralPath 'dist\SHA256SUMS.txt' -Encoding UTF8
} finally { Pop-Location }
