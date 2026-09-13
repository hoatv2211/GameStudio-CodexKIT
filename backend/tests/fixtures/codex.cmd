@echo off
if not "%FAKE_CODEX_ARGS%"=="" echo %* > "%FAKE_CODEX_ARGS%"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0fake-codex.ps1"
