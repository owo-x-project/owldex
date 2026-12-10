:; exec sh "$(dirname "$0")/owldex" "$@" #
@echo off
rem owldex launcher for cmd and PowerShell. Keep this file ASCII only:
rem cmd reads batch files in the console code page.
rem The version and the checksum are written at release time.
setlocal
set "OWLDEX_VERSION=0.4.0"
set "OWLDEX_RELEASE_VERSION=%OWLDEX_VERSION%"
set "OWLDEX_BASE_URL=https://github.com/owo-x-project/owldex/releases/download"
set "OWLDEX_SHA256=189c637009fdf7d37b133eddbe28c69298a8e0ebdba9aad5011ca3cd40d8d309"

rem Hooks only run in a project that has owldex installed.
if /i not "%~1"=="hook" goto platform
set "OWLDEX_PROJECT=%CLAUDE_PROJECT_DIR%"
if not defined OWLDEX_PROJECT set "OWLDEX_PROJECT=%CD%"
:find_project
if exist "%OWLDEX_PROJECT%\docs\specs\." goto found_project
for %%I in ("%OWLDEX_PROJECT%\..") do set "OWLDEX_PARENT=%%~fI"
if /i "%OWLDEX_PARENT%"=="%OWLDEX_PROJECT%" exit /b 0
set "OWLDEX_PROJECT=%OWLDEX_PARENT%"
goto find_project
:found_project
if not exist "%OWLDEX_PROJECT%\docs\owldex.toml" exit /b 0
:platform

rem Arm Windows runs the x64 build under emulation.
set "OWLDEX_ARCH=%PROCESSOR_ARCHITECTURE%"
if defined PROCESSOR_ARCHITEW6432 set "OWLDEX_ARCH=%PROCESSOR_ARCHITEW6432%"
if /i not "%OWLDEX_ARCH%"=="AMD64" if /i not "%OWLDEX_ARCH%"=="ARM64" (
  echo owldex: unsupported CPU: %OWLDEX_ARCH% 1>&2
  exit /b 1
)
if not defined LOCALAPPDATA (
  echo owldex: LOCALAPPDATA is not set 1>&2
  exit /b 1
)

set "OWLDEX_CACHE=%LOCALAPPDATA%\owldex"
if defined CLAUDE_PLUGIN_DATA set "OWLDEX_CACHE=%CLAUDE_PLUGIN_DATA%"
set "OWLDEX_DIR=%OWLDEX_CACHE%\%OWLDEX_VERSION%"
set "OWLDEX_EXE=%OWLDEX_DIR%\owldex.exe"

if not exist "%OWLDEX_EXE%" goto fetch
rem Record the use. Start even if this fails.
copy /b "%OWLDEX_DIR%\last-used"+,, "%OWLDEX_DIR%\last-used" >nul 2>&1
goto start

:fetch
set "OWLDEX_SELF=%~f0"
rem Windows PowerShell cannot load its own modules with the module path
rem inherited from PowerShell 7, so let it use its default.
set "PSModulePath="
powershell -NoProfile -ExecutionPolicy Bypass -Command "$s = [IO.File]::ReadAllText($env:OWLDEX_SELF); iex $s.Substring($s.IndexOf('#' + '#powershell'))"
if errorlevel 1 exit /b 1

:start
"%OWLDEX_EXE%" %*
exit /b %ERRORLEVEL%

##powershell
# Fetch into a temporary file in the version directory, verify, then rename.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
function Fail($message) {
  [Console]::Error.WriteLine("owldex: $message")
  exit 1
}
$dir = $env:OWLDEX_DIR
$exe = $env:OWLDEX_EXE
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$last = Join-Path $dir 'last-used'
if (Test-Path $last) { (Get-Item $last).LastWriteTime = Get-Date } else { New-Item -ItemType File -Path $last | Out-Null }
$url = "$env:OWLDEX_BASE_URL/v$env:OWLDEX_VERSION/owldex-x86_64-pc-windows-msvc.exe"
$temp = Join-Path $dir ".owldex.exe.$PID.tmp"
try {
  Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $temp
} catch {
  Remove-Item -Force -ErrorAction SilentlyContinue $temp
  Fail "cannot download $url ($($_.Exception.Message))"
}
$actual = (Get-FileHash -Algorithm SHA256 -Path $temp).Hash.ToLowerInvariant()
if (-not $env:OWLDEX_SHA256 -or $actual -ne $env:OWLDEX_SHA256.ToLowerInvariant()) {
  Remove-Item -Force -ErrorAction SilentlyContinue $temp
  Fail "checksum mismatch for $url; the download is not used"
}
try {
  Move-Item -Force -Path $temp -Destination $exe
} catch {
  Remove-Item -Force -ErrorAction SilentlyContinue $temp
  if (-not (Test-Path $exe)) { Fail "cannot place $exe" }
}
# Remove other versions unused for 30 days or without last-used. Keep what cannot be removed.
$limit = (Get-Date).AddDays(-30)
Get-ChildItem -Directory -Path $env:OWLDEX_CACHE | Where-Object { $_.Name -ne $env:OWLDEX_VERSION } | ForEach-Object {
  $used = Join-Path $_.FullName 'last-used'
  if (-not (Test-Path $used) -or (Get-Item $used).LastWriteTime -lt $limit) {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $_.FullName
  }
}
exit 0
