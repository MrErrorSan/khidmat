<#
.SYNOPSIS
  Samples a process and, listed separately, its child processes: working set, private bytes and peak working set
  in MB, at set times (A12, D13). From Raasta.
.EXAMPLE
  ./scripts/measure-ram.ps1                       # a running khidmat at 20, 40, 60 and 80 s from now
  ./scripts/measure-ram.ps1 explorer -At 1,3
  ./scripts/measure-ram.ps1 -Exe target\release\khidmat.exe -ArgumentList --tray
#>
param(
    [string]$Name = 'khidmat',
    [string[]]$At = @('20', '40', '60', '80'),
    [string]$Exe,
    [string[]]$ArgumentList
)
$ErrorActionPreference = 'Stop'

if ($Exe) {
    $Name = [IO.Path]::GetFileNameWithoutExtension($Exe)
    $start = @{ FilePath = $Exe; PassThru = $true }
    if ($ArgumentList) { $start.ArgumentList = $ArgumentList }
    $launched = Start-Process @start
    Write-Host "Started $Name (PID $($launched.Id))"
}
$clock = [Diagnostics.Stopwatch]::StartNew()

function Row($t, $role, $p) {
    [pscustomobject]@{
        'At (s)'     = $t
        Role         = $role
        Process      = $p.ProcessName
        PID          = $p.Id
        'WS MB'      = [math]::Round($p.WorkingSet64 / 1MB, 1)
        'Private MB' = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
        'Peak WS MB' = [math]::Round($p.PeakWorkingSet64 / 1MB, 1)
    }
}

# Also accepts "1,3" as one string, which is what powershell -File passes.
$times = $At -split ',' | ForEach-Object { [int]$_ } | Sort-Object
$rows = foreach ($t in $times) {
    $wait = $t * 1000 - $clock.ElapsedMilliseconds
    if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
    $procs = @(Get-Process -Name $Name -ErrorAction SilentlyContinue)
    if ($launched) { $procs = @($procs | Where-Object Id -eq $launched.Id) }
    if (-not $procs) { Write-Warning "${t}s: no process named $Name"; continue }
    foreach ($p in $procs) {
        Row $t 'main' $p
        foreach ($c in @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)")) {
            $child = Get-Process -Id $c.ProcessId -ErrorAction SilentlyContinue
            if ($child) { Row $t 'child' $child }
        }
    }
}
$rows | Format-Table -AutoSize
