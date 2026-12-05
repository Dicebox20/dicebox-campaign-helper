# DCH owner-only internal development launcher.
# Enrollment is scoped to this single child process, not Windows/user environment.
[CmdletBinding()]
param([switch]$DryRun)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$canonical = (Resolve-Path -LiteralPath $root -ErrorAction Stop).ProviderPath
$exe = Join-Path $canonical 'apps\campaign-helper-desktop\src-tauri\target\release\dicebox-campaign-helper-desktop.exe'
if (-not (Test-Path -LiteralPath (Join-Path $canonical '.git'))) { throw 'DCH Git checkout required' }
if (-not (Test-Path -LiteralPath (Join-Path $canonical 'package.json'))) { throw 'DCH source checkout required' }
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Verified main DCH executable missing' }
$running = @(Get-CimInstance Win32_Process -Filter "Name='dicebox-campaign-helper-desktop.exe'" -ErrorAction SilentlyContinue)
if ($running.Count -gt 0) {
  throw 'DCH is already running. Close the existing DCH session before starting owner development mode.'
}
if ($DryRun) {
  Write-Output "OWNER_FOREMAN_LAUNCH_READY=true"
  Write-Output "SOURCE_ROOT=$canonical"
  Write-Output "EXE_PATH=$exe"
  Write-Output "ENV_SCOPE=CHILD_PROCESS_ONLY"
  return
}
# Explicit child environment; do not rely on ShellExecute or parent process inheritance.
$start = New-Object System.Diagnostics.ProcessStartInfo
$start.FileName = $exe
$start.WorkingDirectory = Split-Path -Parent $exe
$start.UseShellExecute = $false
$start.EnvironmentVariables['DCH_OWNER_SELFDEV_RELEASE'] = 'enabled'
$start.EnvironmentVariables['DCH_DEV_SANDBOX_ROOT'] = $canonical
$p = [System.Diagnostics.Process]::Start($start)
if ($null -eq $p) { throw 'DCH launch did not start a process' }
Write-Output "OWNER_FOREMAN_LAUNCH_PID=$($p.Id)"
