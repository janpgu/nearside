$ErrorActionPreference = 'Stop'
$target = Join-Path $env:LOCALAPPDATA 'Programs\Nearside\Nearside.exe'
$session = (Get-Process -Id $PID).SessionId
$servers = @()
foreach ($p in Get-Process -Name Nearside -ErrorAction SilentlyContinue) {
    if ($p.SessionId -ne $session -or $p.Path -ne $target) { continue }
    $null = $p.Handle
    $info = Get-CimInstance Win32_Process -OperationTimeoutSec 4 -Filter ('ProcessId=' + $p.Id)
    if ($p.HasExited) { continue }
    if ($info.ExecutablePath -ne $target -or
        $info.CommandLine -cnotmatch '^\s*(?:\x22[^\x22]+\x22|[^\s\x22]+)\s+(?:--mcp|\x22--mcp\x22)\s*$') { exit 1 }
    $servers += $p
}
foreach ($server in $servers) {
    if (!$server.HasExited) {
        $server.Kill()
        if (!$server.WaitForExit(2000)) { exit 1 }
    }
}
