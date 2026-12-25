param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\filesign.exe'),
    [string]$OutputDirectory = (Join-Path $PSScriptRoot '..\work\screenshots')
)
$ErrorActionPreference = 'Stop'
$Executable = (Resolve-Path -LiteralPath $Executable).Path
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Force -Path $OutputDirectory | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class FileSignScreenshot {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left,Top,Right,Bottom; }
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,out Rect r);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h,IntPtr d);
    [DllImport("gdi32.dll")] public static extern bool BitBlt(IntPtr d,int x,int y,int w,int h,IntPtr s,int a,int b,uint rop);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint k,uint map);
    [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr h,IntPtr r,IntPtr region,uint flags);
}
'@
function Get-FileSignScreenshotWindow([Diagnostics.Process]$Process) {
    $Process.Refresh()
    if ($Process.HasExited) { throw "FileSign exited with code $($Process.ExitCode)" }
    $handle = $Process.MainWindowHandle
    if ($handle -eq 0) { throw 'FileSign window was not created' }
    $bounds = [FileSignScreenshot+Rect]::new()
    if (![FileSignScreenshot]::GetClientRect($handle, [ref]$bounds)) { throw 'Cannot read window bounds' }
    [PSCustomObject]@{ Handle = $handle; Width = $bounds.Right; Height = $bounds.Bottom; Scale = [FileSignScreenshot]::GetDpiForWindow($handle) / 96.0 }
}
function Send-FileSignScreenshotKey($Window, [uint32]$Key) {
    $scan = [long][FileSignScreenshot]::MapVirtualKey($Key, 0)
    $down = [IntPtr]($scan * 65536 + 1)
    $up = [IntPtr]($scan * 65536 + 1 + 3221225472)
    $null = [FileSignScreenshot]::PostMessage($Window.Handle, 0x100, [IntPtr]$Key, $down)
    $null = [FileSignScreenshot]::PostMessage($Window.Handle, 0x101, [IntPtr]$Key, $up)
    Start-Sleep -Milliseconds 100
}
function Save-FileSignScreenshot($Window, [string]$Name) {
    $null = [FileSignScreenshot]::RedrawWindow($Window.Handle, [IntPtr]::Zero, [IntPtr]::Zero, 0x101)
    Start-Sleep -Milliseconds 150
    $image = [Drawing.Bitmap]::new($Window.Width, $Window.Height)
    $graphics = [Drawing.Graphics]::FromImage($image)
    $destination = $graphics.GetHdc()
    $source = [FileSignScreenshot]::GetDC($Window.Handle)
    try {
        if (![FileSignScreenshot]::BitBlt($destination, 0, 0, $Window.Width, $Window.Height, $source, 0, 0, 0x00CC0020)) {
            throw 'Cannot capture the FileSign client area'
        }
    } finally {
        $null = [FileSignScreenshot]::ReleaseDC($Window.Handle, $source)
        $graphics.ReleaseHdc($destination)
        $graphics.Dispose()
    }
    try { $image.Save((Join-Path $OutputDirectory $Name), [Drawing.Imaging.ImageFormat]::Png) }
    finally { $image.Dispose() }
}
function Stop-FileSignScreenshotProcess([Diagnostics.Process]$Process) {
    $Process.Refresh()
    if (!$Process.HasExited) {
        $null = $Process.CloseMainWindow()
        if (!$Process.WaitForExit(3000)) { throw 'The screenshot process did not close' }
    }
}
$previousDpi = [FileSignScreenshot]::SetThreadDpiAwarenessContext([IntPtr](-4))
try {
    $process = Start-Process -FilePath $Executable -ArgumentList '--demo' -WindowStyle Hidden -PassThru
    try {
        Start-Sleep -Seconds 2
        $window = Get-FileSignScreenshotWindow $process
        Save-FileSignScreenshot $window 'sign.png'
        foreach ($step in 1..3) { Send-FileSignScreenshotKey $window 9 }
        Send-FileSignScreenshotKey $window 13
        $window = Get-FileSignScreenshotWindow $process
        if ([math]::Round($window.Height / $window.Scale) -ne 569) { throw 'Certificate picker did not open' }
        Save-FileSignScreenshot $window 'picker.png'
    } finally { Stop-FileSignScreenshotProcess $process }

    # Creates an isolated in-memory test certificate, without changing certificate stores.
    & (Join-Path $PSScriptRoot 'test-verification.ps1') -Executable $Executable
    $signature = (Resolve-Path (Join-Path $PSScriptRoot '..\work\verification\document.sig')).Path
    $process = Start-Process -FilePath $Executable -ArgumentList ('"' + $signature + '"') -WindowStyle Hidden -PassThru
    try {
        Start-Sleep -Seconds 2
        $window = Get-FileSignScreenshotWindow $process
        Save-FileSignScreenshot $window 'verify.png'
        $height = [int]($window.Height / $window.Scale)
        foreach ($step in 1..6) { Send-FileSignScreenshotKey $window 9 }
        Send-FileSignScreenshotKey $window 13
        $deadline = (Get-Date).AddSeconds(15)
        do {
            Start-Sleep -Milliseconds 250
            $window = Get-FileSignScreenshotWindow $process
        } while ([math]::Round($window.Height / $window.Scale) -eq $height -and (Get-Date) -lt $deadline)
        if ([math]::Round($window.Height / $window.Scale) -eq $height) { throw 'Verification result did not appear' }
        Save-FileSignScreenshot $window 'verification-result.png'
    } finally { Stop-FileSignScreenshotProcess $process }
    Write-Output "Screenshots saved in $OutputDirectory"
} finally {
    $null = [FileSignScreenshot]::SetThreadDpiAwarenessContext($previousDpi)
}
