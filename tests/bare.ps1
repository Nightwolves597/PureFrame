# On a real Windows 11 machine, with every "stop it" setting on: what goes away while a game runs, whether sound,
# internet, sign-in and security still work without it, and whether all of it comes back. Then the same with PureFrame
# killed in the middle of the game.
param([Parameter(Mandatory)] [string] $Exe, [string] $Out = 'bare')
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$cfgDir = "$env:APPDATA\PureFrame"; $dataDir = "$env:LOCALAPPDATA\PureFrame"; $log = "$dataDir\pureframe.log"
$script:failed = 0
function Check($what, [bool] $ok) {
    if ($ok) { Write-Host "PASS  $what" } else { Write-Host "::error::FAIL  $what"; $script:failed++ }
}
function WaitFor([scriptblock] $cond, [int] $seconds) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 500 }
    return [bool](& $cond)
}
function LogCount([string] $text) { if (Test-Path $log) { @(Select-String -Path $log -SimpleMatch $text).Count } else { 0 } }
Add-Type -Namespace Win -Name Desk -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string c, string t);'
function Taskbar { [Win.Desk]::FindWindow('Shell_TrayWnd', [NullString]::Value) -ne [IntPtr]::Zero }
function Services { @(Get-CimInstance Win32_Service -Filter "State='Running'" | ForEach-Object Name) }
# Services that start only when needed also leave when they're done, so being started counts. The rest must be running.
function Missing($stopped) {
    $running = Services
    $byThemselves = Get-CimInstance Win32_Service -Filter "StartMode='Manual'" | ForEach-Object Name
    @($stopped | Where-Object { $_ -notin $running -and $_ -notin $byThemselves })
}
function UsedMB { $o = Get-CimInstance Win32_OperatingSystem; [int](($o.TotalVisibleMemorySize - $o.FreePhysicalMemory) / 1KB) }
function Online { try { (Invoke-WebRequest https://github.com -UseBasicParsing -TimeoutSec 20).StatusCode -eq 200 } catch { $false } }

$work = (New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\pf").FullName
Set-Content "$work\g.cs" 'using System.Windows.Forms; static class P { [System.STAThread] static void Main() { Application.Run(new Form { Text = "game" }); } }'
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /out:"$work\pffakegame.exe" /r:System.Windows.Forms.dll "$work\g.cs"

$keep = @(Get-CimInstance Win32_Process | ForEach-Object { $_.Name.ToLower() } | Sort-Object -Unique) + 'pwsh.exe', 'conhost.exe', 'openconsole.exe'
New-Item -ItemType Directory -Force $cfgDir | Out-Null
@{ ConfigVersion = 2; StripWindows = $true; CloseTaskbar = $true; AskedAutoStart = $true; AlwaysKeep = $keep; Games = @('pffakegame.exe'); GameExitGraceSeconds = 3 } |
    ConvertTo-Json | Set-Content "$cfgDir\config.json"

try {
    Write-Host "Windows: $((Get-CimInstance Win32_OperatingSystem).Caption) $([Environment]::OSVersion.Version)"
    $hadBar = Taskbar
    Write-Host "Taskbar at the start: $hadBar"
    if (-not $hadBar) { Start-Process explorer.exe; Write-Host "Started one: $(WaitFor { Taskbar } 30)"; Start-Sleep 10 }
    # Internet and Bluetooth parts that aren't always on by themselves on a test machine.
    foreach ($n in 'WlanSvc', 'bthserv', 'WFDSConMgrSvc', 'DevQueryBroker', 'DeviceAssociationService', 'DPS', 'SSDPSRV', 'fdPHost', 'NcbService', 'Netman', 'RmSvc') {
        Start-Service $n -ErrorAction SilentlyContinue
    }
    Start-Sleep 2
    $before = Services
    $net = @($before | Where-Object { $_ -match '^(WlanSvc|bthserv|WFDSConMgrSvc|DevQueryBroker|DeviceAssociationService|DPS|SSDPSRV|NcbService|RmSvc|Dhcp|Dnscache|nsi|netprofm|Wcmsvc|iphlpsvc|CDPSvc|CDPUserSvc.*|BluetoothUserService.*)$' })
    $sound = 'Audiosrv', 'AudioEndpointBuilder' | Where-Object { $_ -in $before }
    $security = 'WinDefend', 'mpssvc', 'BFE' | Where-Object { $_ -in $before }

    $pf = Start-Process $Exe -ArgumentList '--tray' -PassThru
    Start-Sleep 8
    $usedBefore = UsedMB
    $game = Start-Process "$work\pffakegame.exe" -PassThru
    $done = WaitFor { (LogCount 'RAM in use on the whole PC') -ge 1 } 90
    Check 'boost finishes' $done
    if (-not $done) { $pf.Refresh(); throw "PureFrame $(if ($pf.HasExited) { "crashed ($($pf.ExitCode))" } else { 'is stuck' })" }
    Start-Sleep 10
    $during = Services
    $usedDuring = UsedMB
    # What PureFrame says it stopped. Others come and go by themselves, so before and after can't simply be compared.
    $gone = @((Get-Content -Raw "$dataDir\session.json" | ConvertFrom-Json).StoppedServices)
    Write-Host "SERVICES running before: $($before.Count), during: $($during.Count)"
    Write-Host "STOPPED $($gone -join ' ')"
    Write-Host "STILL RUNNING $($during -join ' ')"
    Write-Host "RAM in use: $usedBefore MB -> $usedDuring MB"
    Get-CimInstance Win32_Process | Sort-Object WorkingSetSize -Descending | Select-Object -First 25 Name, SessionId, @{ n = 'MB'; e = { [int]($_.WorkingSetSize / 1MB) } } | Format-Table | Out-String | Write-Host
    Check 'services were stopped' ($gone.Count -ge 5)
    $cut = @($net | Where-Object { $_ -in $gone })
    Check "internet and Bluetooth services were left alone ($($net -join ', '))" ($net.Count -ge 6 -and -not $cut)
    Check 'the taskbar is closed' (-not (Taskbar))
    Check 'internet works' (Online)
    Check "sound still runs ($($sound -join ', '))" (-not ($sound | Where-Object { $_ -notin $during }))
    Check "security still runs ($($security -join ', '))" (-not ($security | Where-Object { $_ -notin $during }))
    Check 'game still running' (-not $game.HasExited)
    Check 'a program can still be started' ((Start-Process cmd.exe '/c exit 7' -PassThru -Wait).ExitCode -eq 7)

    $game.Kill()
    Check 'everything is put back' (WaitFor { (LogCount "Everything's back") -ge 1 } 120)
    Check 'the taskbar is back' (Taskbar)
    Start-Sleep 5
    Check "all $($gone.Count) stopped services were started again" ((LogCount "Started $($gone.Count) Windows services again") -ge 1)
    $missing = Missing $gone
    Check "and are running (missing: $($missing -join ' '))" (-not $missing)
    Check 'session file cleaned up' (-not (Test-Path "$dataDir\session.json"))
    Start-Sleep 15

    # Killed mid-game: the taskbar comes back by itself, the rest when PureFrame is opened again.
    $game = Start-Process "$work\pffakegame.exe" -PassThru
    Check 'boost starts again' (WaitFor { (LogCount 'RAM in use on the whole PC') -ge 2 } 90)
    Check 'the taskbar is closed again' (-not (Taskbar))
    $again = @((Get-Content -Raw "$dataDir\session.json" | ConvertFrom-Json).StoppedServices)
    $pf.Kill()
    Check 'the taskbar comes back after a crash' (WaitFor { Taskbar } 40)
    $game.Kill()
    Start-Sleep 3
    $left = @(Get-Process PureFrame* -ErrorAction SilentlyContinue).Count
    Check "no copies left behind ($left)" ($left -eq 0)
    $pf = Start-Process $Exe -ArgumentList '--tray' -PassThru
    Check 'opening it again puts the rest back' (WaitFor { (LogCount "Everything's back") -ge 2 } 120)
    Start-Sleep 5
    Check "all $($again.Count) services were started again" ((LogCount "Started $($again.Count) Windows services again") -ge 1)
    $missing = Missing $again
    Check "and are running (missing: $($missing -join ' '))" (-not $missing)
    Check 'no errors in the log' (-not (Select-String -Path $log -Pattern 'Error:|Fatal error|Couldn''t' -Quiet))
}
catch { Write-Host "::error::Test script stopped: $_ $($_.ScriptStackTrace)"; throw }
finally {
    Get-Process PureFrame*, pffakegame -ErrorAction SilentlyContinue | Stop-Process -Force
    if (Test-Path $log) { Copy-Item $log "$Out\pureframe.log"; Write-Host '--- pureframe.log'; Get-Content $log }
}
if ($script:failed) { throw "$script:failed check(s) failed" }
Write-Host 'All checks passed.'
