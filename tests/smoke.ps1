# Runs the real PureFrame.exe on a real Windows machine (GitHub's), start to finish:
# open -> fake game starts -> apps close -> game ends -> everything is back. Then sign-in, "Restart as admin", and
# opening it over version 1 in the middle of a game. Also measures what it costs while it's just watching.
param([Parameter(Mandatory)] [string] $Exe, [string] $Old, [string] $Out = 'smoke')
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
if ($Old) { $Old = (Resolve-Path $Old).Path }
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$cfgDir = "$env:APPDATA\PureFrame"; $dataDir = "$env:LOCALAPPDATA\PureFrame"; $log = "$dataDir\pureframe.log"
$dvr = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR'
$script:failed = 0

function Check($what, [bool] $ok) {
    if ($ok) { Write-Host "PASS  $what" } else { Write-Host "::error::FAIL  $what"; $script:failed++ }
}
function WaitFor([scriptblock] $cond, [int] $seconds) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 500 }
    return [bool](& $cond)
}
function LogHas([string] $text) { (Test-Path $log) -and [bool](Select-String -Path $log -SimpleMatch $text -Quiet) }

Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
function Window([string] $title) {
    $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), $title
    $root = [Windows.Automation.AutomationElement]::RootElement
    $w = $root.FindFirst('Children', $c)
    if (-not $w) { $w = $root.FindFirst('Descendants', $c) }
    $w
}
# Presses something the way a screen reader does, which also proves screen readers can.
function Click($window, [string] $button) {
    $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), $button
    if (-not (WaitFor { $script:hit = $window.FindFirst('Descendants', $c); $null -ne $script:hit } 10)) { return $false }
    foreach ($kind in [Windows.Automation.InvokePattern], [Windows.Automation.TogglePattern], [Windows.Automation.SelectionItemPattern]) {
        $p = $null
        if (-not $script:hit.TryGetCurrentPattern($kind::Pattern, [ref] $p)) { continue }
        if ($p -is [Windows.Automation.InvokePattern]) { $p.Invoke() } elseif ($p -is [Windows.Automation.TogglePattern]) { $p.Toggle() } else { $p.Select() }
        return $true
    }
    $false
}
# Rows further down the list only exist while they're on screen, so this scrolls to them.
function ClickRow($window, [string] $button) {
    $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), $button
    # A program that was just opened may still be grabbing the keyboard, so make sure PureFrame has it each time.
    $shell = New-Object -ComObject WScript.Shell
    function Keys([string] $k) { $shell.AppActivate($pf.Id) | Out-Null; Start-Sleep -Milliseconds 200; [System.Windows.Forms.SendKeys]::SendWait($k) }
    Keys '{HOME}'
    foreach ($i in 1..15) {
        Start-Sleep -Milliseconds 700
        if ($window.FindFirst('Descendants', $c)) { return Click $window $button }
        Keys $(if ($i -eq 8) { '{HOME}' } else { '{PGDN}' })
    }
    $false
}
# What a copy costs while hidden and just watching: private RAM, like Task Manager shows, and CPU time.
function Cost([string] $what, $process) {
    Start-Sleep 20 # let it settle after starting
    $process.Refresh(); $before = $process.TotalProcessorTime.TotalMilliseconds
    Start-Sleep 40
    $process.Refresh(); $cpu = ($process.TotalProcessorTime.TotalMilliseconds - $before) / 40
    $ram = (Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($process.Id)").WorkingSetPrivate / 1MB
    Write-Host ("COST  {0}: {1:n1} MB RAM, {2:n2} ms CPU per second" -f $what, $ram, $cpu)
    [pscustomobject]@{ Ram = $ram; Cpu = $cpu }
}
function Shot([string] $name) {
    try {
        $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
        $bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
        $g = [Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
        $bmp.Save("$Out\$name.png"); $g.Dispose(); $bmp.Dispose()
    } catch { Write-Host "no screenshot: $_" }
}

# Two tiny stand-in programs: one plays the game, one is an app that should close and come back.
$src = @'
using System; using System.Windows.Forms;
static class P { [STAThread] static void Main() { Application.Run(new Form { Text = "TITLE", Width = 420, Height = 260 }); } }
'@
$work = (New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\pf").FullName
$csc = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
foreach ($n in 'fakegame', 'fakeapp') {
    Set-Content "$work\$n.cs" $src.Replace('TITLE', "pf $n")
    & $csc /nologo /target:winexe /out:"$work\pf$n.exe" /r:System.Windows.Forms.dll "$work\$n.cs"
}
Copy-Item "$work\pffakeapp.exe" "$work\pfkept.exe"
$many = 1..3 | ForEach-Object { "pfmany$_" }
foreach ($n in $many) { Copy-Item "$work\pffakeapp.exe" "$work\$n.exe" }
Add-Type -Namespace Win -Name Api -MemberDefinition '[DllImport("user32.dll")] public static extern bool IsIconic(System.IntPtr h);'
# One that asks before it closes, like an editor with unsaved work.
Set-Content "$work\asks.cs" @'
using System; using System.Windows.Forms;
static class P { [STAThread] static void Main() { var f = new Form { Text = "pf asks", Width = 420, Height = 260 };
  f.FormClosing += (s, e) => e.Cancel = MessageBox.Show(f, "Save changes?", "pf asks", MessageBoxButtons.YesNoCancel) == DialogResult.Cancel;
  Application.Run(f); } }
'@
& $csc /nologo /target:winexe /out:"$work\pfasks.exe" /r:System.Windows.Forms.dll "$work\asks.cs"

# A settings file from an early version 1: the window must still open (that default used to hide it).
New-Item -ItemType Directory -Force $cfgDir | Out-Null
# Everything already running belongs to the test machine (its agent is a "background app" too), so it's kept.
$keep = @(Get-CimInstance Win32_Process | ForEach-Object { $_.Name.ToLower() } | Sort-Object -Unique) + 'pwsh.exe', 'conhost.exe', 'openconsole.exe'
@{ ConfigVersion = 1; StartMinimized = $true; StopWindowsServices = $false; AlwaysKeep = @($keep) + 'pfkept.exe'; Games = @('pffakegame.exe'); GameExitGraceSeconds = 3 } | ConvertTo-Json | Set-Content "$cfgDir\config.json"
New-Item -Force $dvr | Out-Null
Set-ItemProperty $dvr HistoricalCaptureEnabled 1 -Type DWord
Set-ItemProperty $dvr AppCaptureEnabled 1 -Type DWord
$pers = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
New-Item -Force $pers | Out-Null
Set-ItemProperty $pers EnableTransparency 1 -Type DWord

$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (-not (Test-Path $run)) { New-Item -Force $run | Out-Null }
# This machine runs everything as admin, so PureFrame uses its sign-in task here; normal users get the Run entry.
function TaskExe { (Get-ScheduledTask PureFrame -ErrorAction SilentlyContinue).Actions.Execute }

try {
    # Opened through Explorer, like a person would (things the test script starts count as the script's own).
    explorer.exe "$work\pffakeapp.exe"
    Check 'stand-in app runs' (WaitFor { Get-Process pffakeapp -ErrorAction SilentlyContinue } 20)
    $pf = Start-Process $Exe -PassThru
    Check 'dashboard opens' (WaitFor { $null -ne (Window 'PureFrame') } 40)
    Start-Sleep 6; Shot '1-home'
    $w = Window 'PureFrame'
    Check 'opening it does not turn on automatic start' (-not (TaskExe) -and -not (Get-ItemProperty $run).PureFrame)
    Check 'saying yes does' ((Click $w 'Yes, start it') -and (WaitFor { (TaskExe) -eq $Exe } 20))
    Check 'turning automatic start off works' ((Click $w 'Start with Windows') -and (WaitFor { -not (TaskExe) } 15))
    Check 'and on again' ((Click $w 'Start with Windows') -and (WaitFor { (TaskExe) -eq $Exe } 15))
    foreach ($p in 'Usage', 'Your lists', 'Settings', 'Activity') { Check "$p page opens" (Click $w $p); Start-Sleep 2; Shot "2-$($p.ToLower().Replace(' ', '-'))" }
    Click $w 'Settings' | Out-Null
    Check 'a setting can be changed' ((Click $w 'Voice chat') -and (WaitFor { (Get-Content -Raw "$cfgDir\config.json" | ConvertFrom-Json).KeepVoiceChat } 10))
    Click $w 'Home' | Out-Null
    Start-Sleep 3; Shot '2-home-again'

    # The X next to an app: also closes what PureFrame would keep, but never past a "Save changes?".
    foreach ($n in 'pfkept', 'pfasks') { explorer.exe "$work\$n.exe" }
    Check 'two more apps run' (WaitFor { (Get-Process pfkept, pfasks -ErrorAction SilentlyContinue).Count -eq 2 } 20)
    Start-Sleep 4
    Check 'a kept app is closed by its X' ((ClickRow $w 'Close pfkept now') -and (WaitFor { -not (Get-Process pfkept -ErrorAction SilentlyContinue) } 20))
    Check 'one asking to save gets to ask' ((ClickRow $w 'Close pfasks now') -and (WaitFor { LogHas 'is asking you something' } 20))
    Start-Sleep 5
    Check 'and is left open and awake' ([bool](Get-Process pfasks -ErrorAction SilentlyContinue))
    Stop-Process -Name pfasks -Force
    foreach ($n in $many) { explorer.exe "$work\$n.exe" }
    Check 'three more apps run' (WaitFor { @(Get-Process $many -ErrorAction SilentlyContinue).Count -eq 3 } 20)
    Start-Sleep 4

    $game = Start-Process "$work\pffakegame.exe" -PassThru
    Check 'app closes when the game starts' (WaitFor { -not (Get-Process pffakeapp -ErrorAction SilentlyContinue) } 40)
    Check 'boost finishes' (WaitFor { LogHas 'Freed about' } 60)
    Check 'game still running' (-not $game.HasExited)
    Check 'game priority raised' ((Get-Process -Id $game.Id).PriorityClass -eq 'AboveNormal')
    Check 'background recording paused' ((Get-ItemProperty $dvr).HistoricalCaptureEnabled -eq 0)
    Check 'manual clips untouched' ((Get-ItemProperty $dvr).AppCaptureEnabled -eq 1)
    Check 'transparency off' ((Get-ItemProperty $pers).EnableTransparency -eq 0)
    Start-Sleep 4; Shot '3-boosting'

    $game.Kill()
    Check 'app comes back after the game' (WaitFor { Get-Process pffakeapp -ErrorAction SilentlyContinue } 90)
    Start-Sleep 1; Shot '3-coming-back'
    $back = Get-Process pffakeapp -ErrorAction SilentlyContinue | Select-Object -First 1
    Check "app comes back at normal priority ($($back.PriorityClass))" ($back.PriorityClass -eq 'Normal')
    Check 'restore finishes' (WaitFor { LogHas "Everything's back" } 90)
    $came = @(Get-Process ($many + 'pffakeapp') -ErrorAction SilentlyContinue | Sort-Object StartTime)
    $gaps = 1..($came.Count - 1) | ForEach-Object { ($came[$_].StartTime - $came[$_ - 1].StartTime).TotalSeconds }
    Check 'the desktop closed for the game' (LogHas 'Closed the taskbar and desktop')
    Check "all four apps came back ($($came.Count))" ($came.Count -eq 4)
    Check "one at a time (seconds between: $(($gaps | ForEach-Object { $_.ToString('n1') }) -join ', '))" (($gaps | Measure-Object -Minimum).Minimum -ge 2.9)
    Check 'all minimized' (-not ($came | Where-Object { -not [Win.Api]::IsIconic($_.MainWindowHandle) }))
    Stop-Process -Name $many -Force
    Check 'background recording back on' ((Get-ItemProperty $dvr).HistoricalCaptureEnabled -eq 1)
    Check 'transparency back on' ((Get-ItemProperty $pers).EnableTransparency -eq 1)
    Check 'session file cleaned up' (-not (Test-Path "$dataDir\session.json"))

    # The X closes the window, not the app.
    $w = Window 'PureFrame'
    $w.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close()
    Start-Sleep 3; $pf.Refresh()
    Check 'closing the window keeps it watching' (-not $pf.HasExited -and $null -eq (Window 'PureFrame'))
    $second = Start-Process $Exe -PassThru
    Check 'opening it again quits the second copy' (WaitFor { $second.HasExited } 30)
    Check 'and shows the first one' (WaitFor { $null -ne (Window 'PureFrame') } 20)

    # The handover behind "Restart as admin": the new copy waits for the old one, then shows its window.
    # Both kinds of sign-in entry are left pointing at an older download, which the new copy should correct.
    Set-ScheduledTask PureFrame -Action (New-ScheduledTaskAction -Execute 'C:\old\PureFrame-1.0.0.exe' -Argument '--tray') | Out-Null
    Set-ItemProperty $run PureFrame '"C:\old\PureFrame-1.0.0.exe" --tray'
    $next = Start-Process $Exe -ArgumentList '--wait', '--show' -PassThru
    Start-Sleep 5
    Check 'new copy waits while the old one runs' (-not $next.HasExited)
    $pf.Kill(); $pf.WaitForExit()
    Check 'new copy opens its window' (WaitFor { $next.Refresh(); $next.MainWindowTitle -eq 'PureFrame' } 40)
    Check 'sign-in task follows the new copy' ((TaskExe) -eq $Exe)
    Check 'startup entry follows the new copy' ((Get-ItemProperty $run).PureFrame -eq "`"$Exe`" --tray")

    # Sign-in: run the task Windows would run, then just start a game without touching PureFrame.
    $next.Kill(); $next.WaitForExit()
    Check 'stand-in app is up again' ([bool](Get-Process pffakeapp -ErrorAction SilentlyContinue))
    Start-ScheduledTask PureFrame
    Check 'sign-in task starts PureFrame' (WaitFor { Get-Process PureFrame* -ErrorAction SilentlyContinue } 30)
    Start-Sleep 8
    $auto = Get-Process PureFrame* -ErrorAction SilentlyContinue | Select-Object -First 1
    Check 'starts hidden at sign-in' ($auto -and $auto.MainWindowHandle -eq 0)
    $game = Start-Process "$work\pffakegame.exe" -PassThru
    Check 'game is boosted without opening PureFrame' (WaitFor { -not (Get-Process pffakeapp -ErrorAction SilentlyContinue) } 40)
    Start-Sleep 5
    $game.Kill()
    Check 'app comes back again' (WaitFor { Get-Process pffakeapp -ErrorAction SilentlyContinue } 90)

    $auto.Kill(); $auto.WaitForExit()

    if ($Old) {
        # Version 1 in the middle of a game, then this version is opened over it.
        $v1 = Start-Process $Old -ArgumentList '--tray' -PassThru
        $a = Cost 'version 1.2.2' $v1
        $game = Start-Process "$work\pffakegame.exe" -PassThru
        Check 'version 1 boosts' (WaitFor { (Test-Path "$dataDir\session.json") -and -not (Get-Process pffakeapp -ErrorAction SilentlyContinue) } 60)
        Start-Sleep 6
        $game.Kill()
        $v2 = Start-Process $Exe -ArgumentList '--tray' -PassThru
        Check 'this version replaces it' (WaitFor { $v1.HasExited -and -not $v2.HasExited } 40)
        Check 'and puts back what version 1 closed' (WaitFor { Get-Process pffakeapp -ErrorAction SilentlyContinue } 40)
        Check 'transparency back on' (WaitFor { (Get-ItemProperty $pers).EnableTransparency -eq 1 } 10)
        $b = Cost 'this version' $v2
        Check 'uses less RAM than version 1' ($b.Ram -lt $a.Ram / 4)
        Check 'uses less CPU than version 1' ($b.Cpu -lt $a.Cpu)
    }
    Check 'no errors in the log' (-not (Select-String -Path $log -Pattern 'Error:|UI error|Fatal error|While exiting|Couldn''t' -Quiet))
}
catch { Write-Host "::error::Test script stopped: $_ $($_.ScriptStackTrace)"; throw }
finally {
    Get-Process PureFrame*, pffakeapp, pffakegame -ErrorAction SilentlyContinue | Stop-Process -Force
    if (Test-Path $log) { Copy-Item $log "$Out\pureframe.log"; Write-Host '--- pureframe.log'; Get-Content $log }
}
if ($script:failed) { throw "$script:failed check(s) failed" }
Write-Host 'All checks passed.'
