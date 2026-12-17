@echo off
rem ─── Ultimate Toolbox: dev loop (live-reload UI) ─────────────────────────
rem Starts the vite dev server on port 1420 in its own window, then runs the
rem debug app, which loads the UI from that server. Use run-app.bat instead
rem if you just want the app without developing.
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
  echo [1/2] Installing front-end dependencies ^(one time^)...
  call npm install
  if errorlevel 1 (
    echo [X] npm install failed.
    pause
    exit /b 1
  )
)

echo [2/2] Starting the dev server and the app...
start "vite dev server (keep open while developing)" cmd /k "npm run dev"
timeout /t 3 /nobreak >nul
cargo run
pause
