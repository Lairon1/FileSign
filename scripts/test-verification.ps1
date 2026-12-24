param([string]$Executable = (Join-Path $PSScriptRoot '..\target\release\filesign.exe'))
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Security.Cryptography.Pkcs
$folder=Join-Path $PSScriptRoot '..\work\verification'
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$rsa=[System.Security.Cryptography.RSA]::Create(2048)
try {
    $request=[System.Security.Cryptography.X509Certificates.CertificateRequest]::new(
        'CN=FileSign isolated test',$rsa,[System.Security.Cryptography.HashAlgorithmName]::SHA256,
        [System.Security.Cryptography.RSASignaturePadding]::Pkcs1)
    $certificate=$request.CreateSelfSigned([DateTimeOffset]::UtcNow.AddMinutes(-1),[DateTimeOffset]::UtcNow.AddDays(1))
    try {
        $bytes=[System.Text.Encoding]::UTF8.GetBytes('FileSign test bytes 0123456789')
        $cms=[System.Security.Cryptography.Pkcs.SignedCms]::new(
            [System.Security.Cryptography.Pkcs.ContentInfo]::new($bytes),$true)
        $signer=[System.Security.Cryptography.Pkcs.CmsSigner]::new($certificate)
        $cms.ComputeSignature($signer)
        $signature=$cms.Encode()
        [System.IO.File]::WriteAllBytes((Join-Path $folder 'document.xml'),$bytes)
        [System.IO.File]::WriteAllBytes((Join-Path $folder 'document.sig'),$signature)
        $report=Join-Path $folder 'valid.txt'
        $proc=Start-Process -FilePath $Executable -ArgumentList @('--verify-cli',
            ('"'+(Join-Path $folder 'document.xml')+'"'),('"'+(Join-Path $folder 'document.sig')+'"'),('"'+$report+'"')) -WindowStyle Hidden -PassThru -Wait
        if ($proc.ExitCode -ne 0 -or (Get-Content -LiteralPath $report -Raw) -notmatch 'valid=true') { throw 'Valid signature rejected' }
        $bytes[0]=$bytes[0] -bxor 1
        [System.IO.File]::WriteAllBytes((Join-Path $folder 'changed.xml'),$bytes)
        $report=Join-Path $folder 'invalid.txt'
        $proc=Start-Process -FilePath $Executable -ArgumentList @('--verify-cli',
            ('"'+(Join-Path $folder 'changed.xml')+'"'),('"'+(Join-Path $folder 'document.sig')+'"'),('"'+$report+'"')) -WindowStyle Hidden -PassThru -Wait
        if ($proc.ExitCode -eq 0 -or (Get-Content -LiteralPath $report -Raw) -notmatch 'valid=false') { throw 'Tampered file accepted' }
        Write-Output 'PASS: original accepted, altered document rejected, no keys or certificates installed.'
    } finally { $certificate.Dispose() }
} finally { $rsa.Dispose() }
