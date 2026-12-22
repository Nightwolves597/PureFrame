# Runs the real PureFrame.exe on a real Windows machine (GitHub's), start to finish:
# open -> fake game starts -> apps close -> game ends -> everything is back. Also "Restart as admin" handover.
param([Parameter(Mandatory)] [string] $Exe, [string] $Out = 'smoke')
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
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
function Click($window, [string] $button) {
    $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), $button
    $b = $window.FindFirst('Descendants', $c)
    if (-not $b) { return $false }
    # Invoke blocks while a dialog is open, so it's sent from a separate process.
    $h = $b.Current.NativeWindowHandle
    Add-Type -Namespace W -Name U -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);' -ErrorAction SilentlyContinue
    [W.U]::PostMessage([IntPtr] $h, 0xF5, 0, 0)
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

# A version 1 config: the window must still open (that default used to hide it).
New-Item -ItemType Directory -Force $cfgDir | Out-Null
# Everything already running belongs to the test machine (its agent is a "background app" too), so it's kept.
$keep = @(Get-CimInstance Win32_Process | ForEach-Object { $_.Name.ToLower() } | Sort-Object -Unique) + 'pwsh.exe', 'conhost.exe', 'openconsole.exe'
@{ ConfigVersion = 1; StartMinimized = $true; StopWindowsServices = $false; AlwaysKeep = $keep; Games = @('pffakegame.exe'); GameExitGraceSeconds = 3 } | ConvertTo-Json | Set-Content "$cfgDir\config.json"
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
    Check 'asks about automatic start' (WaitFor { $null -ne (Window 'PureFrame: automatic start') } 15)
    Shot '0-question'
    Click (Window 'PureFrame: automatic start') 'Yes' | Out-Null
    Check 'automatic start is set up' (WaitFor { (TaskExe) -eq $Exe } 20)
    Start-Sleep 6; Shot '1-dashboard'
    Check 'breakdown button works' (Click (Window 'PureFrame') 'Usage breakdown')
    Check 'breakdown window opens' (WaitFor { $null -ne (Window 'PureFrame - usage breakdown') } 15)
    Start-Sleep 5; Shot '2-breakdown'
    $b = Window 'PureFrame - usage breakdown'
    if ($b) { Click $b 'CPU' | Out-Null; Start-Sleep 3; Shot '3-breakdown-cpu'; $b.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close() }
    Click (Window 'PureFrame') 'Settings' | Out-Null; Start-Sleep 3; Shot '4-settings'
    $s = Window 'PureFrame settings'
    Check 'settings window opens' ($null -ne $s)
    if ($s) { Click $s 'Cancel' | Out-Null }

    $game = Start-Process "$work\pffakegame.exe" -PassThru
    Check 'app closes when the game starts' (WaitFor { -not (Get-Process pffakeapp -ErrorAction SilentlyContinue) } 40)
    Check 'boost finishes' (WaitFor { LogHas 'Freed about' } 60)
    Check 'game still running' (-not $game.HasExited)
    Check 'game priority raised' ((Get-Process -Id $game.Id).PriorityClass -eq 'AboveNormal')
    Check 'background recording paused' ((Get-ItemProperty $dvr).HistoricalCaptureEnabled -eq 0)
    Check 'manual clips untouched' ((Get-ItemProperty $dvr).AppCaptureEnabled -eq 1)
    Check 'transparency off' ((Get-ItemProperty $pers).EnableTransparency -eq 0)
    Start-Sleep 4; Shot '5-boosting'

    $game.Kill()
    Check 'app comes back after the game' (WaitFor { Get-Process pffakeapp -ErrorAction SilentlyContinue } 90)
    $back = Get-Process pffakeapp -ErrorAction SilentlyContinue | Select-Object -First 1
    Check "app comes back at normal priority ($($back.PriorityClass))" ($back.PriorityClass -eq 'Normal')
    Check 'restore finishes' (WaitFor { LogHas 'reopened' } 60)
    Check 'background recording back on' ((Get-ItemProperty $dvr).HistoricalCaptureEnabled -eq 1)
    Check 'transparency back on' ((Get-ItemProperty $pers).EnableTransparency -eq 1)
    Check 'session file cleaned up' (-not (Test-Path "$dataDir\session.json"))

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
    $second = Start-Process $Exe -PassThru
    Check 'a second copy hands over and quits' (WaitFor { $second.HasExited } 30)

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
    Check 'no errors in the log' (-not (Select-String -Path $log -Pattern 'Error:|UI error|Fatal error|While exiting' -Quiet))
}
catch { Write-Host "::error::Test script stopped: $_ $($_.ScriptStackTrace)"; throw }
finally {
    Get-Process PureFrame*, pffakeapp, pffakegame -ErrorAction SilentlyContinue | Stop-Process -Force
    if (Test-Path $log) { Copy-Item $log "$Out\pureframe.log"; Write-Host '--- pureframe.log'; Get-Content $log }
}
if ($script:failed) { throw "$script:failed check(s) failed" }
Write-Host 'All checks passed.'
