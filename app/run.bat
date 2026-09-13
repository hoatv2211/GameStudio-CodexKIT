@echo off
setlocal

pushd "%~dp0" >nul
if errorlevel 1 (
  echo [run] ERROR: Cannot open the app directory. 1>&2
  exit /b 1
)

set "APP_EXE=%CD%\..\target\release\game-studio-desktop.exe"
if exist "%APP_EXE%" goto launch

echo [run] Release executable not found. Building it now...
call "%~dp0build.bat"
set "RUN_EXIT=%ERRORLEVEL%"
if not "%RUN_EXIT%"=="0" goto build_failed

if not exist "%APP_EXE%" goto executable_missing

:launch
echo [run] Starting Game Studio...
"%APP_EXE%"
set "RUN_EXIT=%ERRORLEVEL%"
popd
exit /b %RUN_EXIT%

:build_failed
echo [run] ERROR: Build failed; the app was not started. 1>&2
popd
exit /b %RUN_EXIT%

:executable_missing
echo [run] ERROR: Build completed without creating the release executable. 1>&2
popd
exit /b 1
