# Aggregate counters only. No command lines, titles, images or key data.
[CmdletBinding(DefaultParameterSetName='Counters')]
param(
    [Parameter(ParameterSetName='Counters')][ValidateRange(1,3600)][int]$Samples = 30,
    [Parameter(ParameterSetName='Counters')][int]$RootProcessId,
    [Parameter(ParameterSetName='Counters')][switch]$Summary,
    [Parameter(ParameterSetName='Camera',Mandatory)][ValidateRange(0,100000)][int[]]$ClickFrames,
    [Parameter(ParameterSetName='Camera')][ValidateRange(1,10000)][double]$CameraFps = 120
)
$ErrorActionPreference = 'Stop'

function Get-Summary($Metric, $Values) {
    $sorted = @($Values | Sort-Object)
    [pscustomobject]@{
        Metric = $Metric
        Samples = $sorted.Count
        Median = if ($sorted.Count) { $sorted[[math]::Ceiling($sorted.Count * 0.5) - 1] }
        P95 = if ($sorted.Count) { $sorted[[math]::Ceiling($sorted.Count * 0.95) - 1] }
        Peak = if ($sorted.Count) { $sorted[-1] }
    }
}

if ($PSCmdlet.ParameterSetName -eq 'Camera') {
    $times = @($ClickFrames | ForEach-Object { [math]::Round($_ * 1000.0 / $CameraFps, 2) })
    Get-Summary ClickToVisibleMs $times
    return
}
if (!$RootProcessId) {
    $windows = @(Get-Process -Name Nearside | Where-Object { $_.MainWindowHandle -ne 0 })
    if ($windows.Count -ne 1) { throw 'Open one Nearside window, or supply -RootProcessId.' }
    $RootProcessId = $windows[0].Id
}

function Get-MirrorSample {
    $all = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,CreationDate,UserModeTime,KernelModeTime,PrivatePageCount
    $members = @{}
    $root = $all | Where-Object ProcessId -eq $RootProcessId
    if (!$root) { throw 'Nearside exited.' }
    $members[$RootProcessId] = $root
    do {
        $size = $members.Count
        foreach ($process in $all) {
            $parent = $members[[int]$process.ParentProcessId]
            if ($parent -and $process.CreationDate -ge $parent.CreationDate) {
                $members[[int]$process.ProcessId] = $process
            }
        }
    } while ($size -ne $members.Count)
    $members
}

$clock = [Diagnostics.Stopwatch]::StartNew()
$previous = Get-MirrorSample
$last = $clock.Elapsed.TotalSeconds
$gpuAvailable = $true
$rows = [Collections.Generic.List[object]]::new()
for ($sample = 1; $sample -le $Samples; $sample++) {
    Start-Sleep -Seconds 1
    $current = Get-MirrorSample
    $now = $clock.Elapsed.TotalSeconds
    $ticks = 0.0
    $memory = 0.0
    foreach ($id in $current.Keys) {
        $process = $current[$id]
        $memory += [double]$process.PrivatePageCount
        $old = $previous[$id]
        if ($old -and $old.CreationDate -eq $process.CreationDate) {
            $ticks += ([double]$process.UserModeTime - $old.UserModeTime) + ([double]$process.KernelModeTime - $old.KernelModeTime)
        }
    }
    $gpu = $null
    if ($gpuAvailable) {
        try {
            $engines = @{}
            foreach ($counter in Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Property Name,UtilizationPercentage) {
                if ($counter.Name -match '^pid_(\d+)_(.+)$' -and $current.ContainsKey([int]$Matches[1])) {
                    $engines[$Matches[2]] += [double]$counter.UtilizationPercentage
                }
            }
            $gpu = ($engines.Values | Measure-Object -Maximum).Maximum
        } catch {
            Write-Warning 'Windows GPU engine counters unavailable. GPU values will be empty.'
            $gpuAvailable = $false
        }
    }
    $row = [pscustomobject]@{
        Seconds = [math]::Round($now, 2)
        Processes = $current.Count
        CpuPercent = [math]::Round($ticks / (100000 * ($now - $last) * [Environment]::ProcessorCount), 2)
        PrivateMiB = [math]::Round($memory / 1MB, 1)
        BusiestGpuEnginePercent = $gpu
    }
    if ($Summary) { $rows.Add($row) } else { $row }
    $last = $now
    $previous = $current
}

if ($Summary) {
    foreach ($metric in 'CpuPercent','PrivateMiB','BusiestGpuEnginePercent') {
        $values = @($rows | ForEach-Object { $_.$metric } | Where-Object { $null -ne $_ })
        Get-Summary $metric $values
    }
}
