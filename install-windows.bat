@echo off
rem Rollscan installer for Windows (UNTESTED). Double-click it.
rem It asks Windows for administrator rights, then runs install-windows.ps1.
echo Starting the Rollscan installer. Windows will ask for administrator rights.
powershell -NoProfile -ExecutionPolicy Bypass -Command "Start-Process powershell -Verb RunAs -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','\"%~dp0install-windows.ps1\"'"
