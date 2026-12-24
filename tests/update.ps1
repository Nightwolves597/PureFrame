# Runs a PureFrame that thinks it's version 2.0.0 and lets it update itself from the real GitHub release: find it,
# download it, check it, swap the files and restart.
param([Parameter(Mandatory)] [string] $Exe)
$ErrorActionPreference = 'Stop'
$log = "$env:LOCALAPPDATA\PureFrame\pureframe.log"
Get-Process PureFrame* -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 2
$dir = (New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\pf-update").FullName
$mine = "$dir\PureFrame.exe"
Copy-Item (Resolve-Path $Exe).Path $mine -Force
$latest = Invoke-RestMethod https://api.github.com/repos/Nightwolves597/PureFrame/releases/latest -Headers @{ Authorization = "Bearer $env:GH_TOKEN" }
$new = $latest.tag_name.TrimStart('v')
$sum = ($latest.assets | Where-Object name -eq "PureFrame-$new-win-x64.exe").digest -replace '^sha256:'
Remove-Item $log -ErrorAction SilentlyContinue

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [Windows.Automation.AutomationElement]
function Named($in, $name) { $in.FindFirst('Descendants', (New-Object Windows.Automation.PropertyCondition $A::NameProperty, $name)) }
function WaitFor([scriptblock] $cond, [int] $seconds) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { $r = & $cond; if ($r) { return $r }; Start-Sleep -Milliseconds 500 }
}
function LogHas($text) { (Test-Path $log) -and (Select-String -Path $log -SimpleMatch $text -Quiet) }
function Press($name) {
    $b = WaitFor { Named $script:w $name } 40
    if (-not $b) { throw "No '$name' button" }
    $b.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
try {
    Start-Process $mine -ArgumentList '--show'
    $script:w = WaitFor { Named $A::RootElement 'PureFrame' } 40
    Press 'Check for updates'
    WaitFor { (LogHas 'is out.') -or (LogHas "didn't work") } 60 | Out-Null
    if (LogHas 'GitHub is busy') { Write-Host '::warning::GitHub allows no more questions from this machine right now, update not tested'; return }
    Press "Update to $new"
    if (-not (WaitFor { LogHas "PureFrame $new started" } 90)) { throw 'The new version never started' }
    if ((Get-FileHash $mine -Algorithm SHA256).Hash -ne $sum) { throw 'The file is not the released one' }
    if (-not (WaitFor { @(Get-Process PureFrame -ErrorAction SilentlyContinue).Count -eq 1 } 20)) { throw 'Not exactly one copy is running' }
    if (Test-Path "$mine.new") { throw 'The download was left behind' }
    Write-Host "PASS  updated itself to $new"
}
finally {
    Get-Process PureFrame* -ErrorAction SilentlyContinue | Stop-Process -Force
    if (Test-Path $log) { Get-Content $log }
}
