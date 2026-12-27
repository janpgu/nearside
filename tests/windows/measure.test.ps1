# Exercise the counter math with a child listed before its parent and a separate process.
$ErrorActionPreference = 'Stop'
$script:count = 0
$missingGpu = $false
function Get-CimInstance($ClassName, $Property) {
    if ($ClassName -like '*GPUEngine') {
        if ($missingGpu) { return }
        foreach ($id in 100,101,102,999) {
            [pscustomobject]@{
                Name = "pid_${id}_luid_0_eng_0_engtype_3D"
                UtilizationPercentage = 5
            }
        }
    } else {
        $script:count++
        foreach ($id in 102,101,100,999) {
            [pscustomobject]@{
                ProcessId = [uint32]$id
                ParentProcessId = [uint32]($id - 1)
                CreationDate = $id
                UserModeTime = 100000 * $script:count
                KernelModeTime = 0
                PrivatePageCount = 1MB * ($script:count - 1)
            }
        }
    }
}

$sample = & "$PSScriptRoot/measure.ps1" -Samples 1 -RootProcessId 100
if ($sample.PrivateMiB -ne 3 -or $sample.BusiestGpuEnginePercent -ne 15 -or
    $sample.Processes -ne 3 -or $sample.CpuPercent -le 0) {
    throw 'Unexpected mirror process totals'
}

$script:count = 0
$missingGpu = $true
$summary = & "$PSScriptRoot/measure.ps1" -Samples 3 -RootProcessId 100 -Summary
$memory = $summary | Where-Object Metric -eq PrivateMiB
$gpu = $summary | Where-Object Metric -eq BusiestGpuEnginePercent
if ($summary.Count -ne 3 -or $memory.Median -ne 6 -or $memory.P95 -ne 9 -or
    $gpu.Samples -ne 0 -or $null -ne $gpu.Peak) {
    throw 'Unexpected percentiles or missing GPU counters'
}

$frames = @(1..19) + 60
$latency = & "$PSScriptRoot/measure.ps1" -CameraFps 240 -ClickFrames $frames
if ($latency.Metric -ne 'ClickToVisibleMs' -or $latency.Samples -ne 20 -or
    $latency.Median -ne 41.67 -or $latency.P95 -ne 79.17 -or $latency.Peak -ne 250) {
    throw 'Unexpected camera-based latency summary'
}
