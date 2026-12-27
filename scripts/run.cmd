@echo off
setlocal
rem Starts run.ps1 also where Windows does not run scripts by itself.
rem PowerShell 7 hands down its own modules, which Windows PowerShell cannot load.
set "PSModulePath="
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run.ps1" %*
