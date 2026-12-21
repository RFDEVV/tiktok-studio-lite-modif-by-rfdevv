@echo off
setlocal
cd /d "%~dp0"
if exist "%~dp0tiktok-studio-lite.exe" (
    start "" "%~dp0tiktok-studio-lite.exe"
) else (
    start "" "%~dp0target\release\tiktok-studio-lite.exe"
)
