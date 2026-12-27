@echo off
rem Starts run.ps1 also where Windows does not run scripts by itself.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run.ps1" %*
