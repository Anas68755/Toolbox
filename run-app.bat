@echo off
rem ─── Ultimate Toolbox: build + run in one double-click ───────────────────
rem Builds the UI (vite) and starts the release app with the UI embedded,
rem so no dev server / localhost is needed. First run compiles for a few
rem minutes; later runs start fast.
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  echo [X] Rust was not found. Install it from https://rustup.rs and reopen this file.
  pause
  exit /b 1
)

where npm >nul 2>nul
if errorlevel 1 (
  echo [X] Node.js/npm was not found. Install it from https://nodejs.org and reopen this file.
  pause
  exit /b 1
)

if not exist node_modules (
  echo [1/3] Installing front-end dependencies ^(one time^)...
  call npm install
  if errorlevel 1 (
    echo [X] npm install failed.
    pause
    exit /b 1
  )
)

echo [2/3] Building the UI and compiling the app ^(first run takes a few minutes^)...
echo       The app window opens by itself when done. Close this window to quit.
call npm run app
if errorlevel 1 (
  echo [X] Build or launch failed - see the messages above.
  pause
  exit /b 1
)
