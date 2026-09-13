@echo off
setlocal

pushd "%~dp0" >nul
if errorlevel 1 (
  echo [build] ERROR: Cannot open the app directory. 1>&2
  exit /b 1
)

where npm.cmd >nul 2>&1
if errorlevel 1 goto npm_missing

if exist "node_modules\" goto package

echo [build] Installing dependencies...
call npm.cmd ci
set "BUILD_EXIT=%ERRORLEVEL%"
if not "%BUILD_EXIT%"=="0" goto install_failed

:package
echo [build] Building the Windows release package...
call npm.cmd run package
set "BUILD_EXIT=%ERRORLEVEL%"
if not "%BUILD_EXIT%"=="0" goto package_failed
if not exist "%CD%\..\target\release\game-studio-desktop.exe" goto artifact_missing

echo [build] Release package completed successfully.
echo [build] EXE: %CD%\..\target\release\game-studio-desktop.exe
popd
exit /b 0

:npm_missing
echo [build] ERROR: npm.cmd was not found. Install Node.js and try again. 1>&2
popd
exit /b 1

:install_failed
echo [build] ERROR: Dependency installation failed. 1>&2
popd
exit /b %BUILD_EXIT%

:package_failed
echo [build] ERROR: Release package failed. 1>&2
popd
exit /b %BUILD_EXIT%

:artifact_missing
echo [build] ERROR: Release package completed without creating %CD%\..\target\release\game-studio-desktop.exe. 1>&2
popd
exit /b 1
