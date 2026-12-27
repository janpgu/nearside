# Exercise the counter math with a child listed before its parent and a separate process.
$ErrorActionPreference = 'Stop'
$script:count = 0
function Get-CimInstance($ClassName, $Property) {
    if ($ClassName -like '*GPUEngine') {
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
                PrivatePageCount = 1MB
            }
        }
    }
}

$sample = & "$PSScriptRoot/measure.ps1" -Samples 1 -RootProcessId 100
if ($sample.PrivateMiB -ne 3 -or $sample.BusiestGpuEnginePercent -ne 15 -or
    $sample.Processes -ne 3 -or $sample.CpuPercent -le 0) {
    throw 'Unexpected mirror process totals'
}
