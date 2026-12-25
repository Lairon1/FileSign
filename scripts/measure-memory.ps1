param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\filesign.exe'),
    [string]$ReferenceExecutable,
    [string]$InputFile,
    [ValidateRange(1,10)][int]$Runs = 3,
    [ValidateRange(3,30)][int]$SettleSeconds = 5
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$reportDirectory = Join-Path $root 'work\memory'
New-Item -ItemType Directory -Force -Path $reportDirectory | Out-Null
$previousProfile = $env:WEBVIEW2_USER_DATA_FOLDER
# Isolate a WebView2 reference build from another FileSign already in use.
# This variable is not used by the native renderer.
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $reportDirectory ([guid]::NewGuid().ToString())
$records = [Collections.Generic.List[object]]::new()
$arguments = '--demo'
if ($InputFile) {
    $resolvedInput = (Resolve-Path -LiteralPath $InputFile).Path
    $arguments = '"' + $resolvedInput + '"'
}

function Get-FileSignProcessTree([int]$RootProcessId) {
    $items = @(Get-CimInstance Win32_Process)
    $ids = [Collections.Generic.HashSet[int]]::new()
    $null = $ids.Add($RootProcessId)
    do {
        $added = $false
        foreach ($item in $items) {
            if ($ids.Contains([int]$item.ParentProcessId) -and $ids.Add([int]$item.ProcessId)) { $added = $true }
        }
    } while ($added)
    return ,$ids
}
function Read-FileSignMemory([Diagnostics.Process]$Process, [string]$Version, [int]$Run, [int]$Sample) {
    $Process.Refresh()
    if ($Process.HasExited) { throw "FileSign exited with code $($Process.ExitCode)" }
    $ids = Get-FileSignProcessTree $Process.Id
    $rows = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process |
        Where-Object { $ids.Contains([int]$_.IDProcess) })
    if ($Process.Id -notin $rows.IDProcess) { throw 'Application process missing from the sample' }
    $privateWorkingSet = [long]($rows | Measure-Object WorkingSetPrivate -Sum).Sum
    $privateBytes = [long]($rows | Measure-Object PrivateBytes -Sum).Sum
    [PSCustomObject]@{
        Version = $Version
        Run = $Run
        Sample = $Sample
        Processes = $rows.Count
        WorkingSetPrivateBytes = $privateWorkingSet
        PrivateBytes = $privateBytes
        RAM_MiB = [math]::Round($privateWorkingSet / 1MB, 2)
        Commit_MiB = [math]::Round($privateBytes / 1MB, 2)
        Timestamp = (Get-Date).ToUniversalTime().ToString('o')
    }
}
try {
    for ($run = 1; $run -le $Runs; $run++) {
        $binaries = @()
        if ($ReferenceExecutable) { $binaries += $ReferenceExecutable }
        $binaries += $Executable
        foreach ($binary in $binaries) {
            $binary = (Resolve-Path -LiteralPath $binary).Path
            $version = (Get-Item -LiteralPath $binary).VersionInfo.ProductVersion
            Write-Output "Sampling $version, run $run of $Runs"
            $process = Start-Process -FilePath $binary -ArgumentList $arguments -WindowStyle Hidden -PassThru
            try {
                Start-Sleep -Seconds $SettleSeconds
                $process.Refresh()
                if ($process.MainWindowHandle -eq 0) { throw 'Application window was not created' }
                foreach ($sample in 1..5) {
                    $records.Add((Read-FileSignMemory $process $version $run $sample))
                    Start-Sleep -Milliseconds 250
                }
            } finally {
                $process.Refresh()
                if (!$process.HasExited) {
                    $null = $process.CloseMainWindow()
                    if (!$process.WaitForExit(3000) -and $process.Path -eq $binary) {
                        $process.Kill()
                        $null = $process.WaitForExit(3000)
                    }
                }
            }
        }
    }
} finally {
    $env:WEBVIEW2_USER_DATA_FOLDER = $previousProfile
}
$records | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath (Join-Path $reportDirectory 'samples.json') -Encoding UTF8
$summary = foreach ($group in $records | Group-Object Version) {
    $data = @($group.Group.RAM_MiB | Sort-Object)
    [PSCustomObject]@{
        Version = $group.Name
        Samples = $data.Count
        RAM_Min_MiB = $data[0]
        RAM_Median_MiB = $data[[int][math]::Floor($data.Count / 2)]
        RAM_Max_MiB = $data[-1]
        ProcessCounts = ($group.Group.Processes | Sort-Object -Unique) -join ','
    }
}
$summary | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $reportDirectory 'summary.json') -Encoding UTF8
$summary | Format-Table -AutoSize
Write-Output "Samples saved in $reportDirectory"
