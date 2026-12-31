@echo off
setlocal
node "%~dp0install.cjs"
if errorlevel 1 (
  echo.
  echo Install failed. If node.exe is not on PATH, install Node.js 18+ first.
)
echo.
pause
