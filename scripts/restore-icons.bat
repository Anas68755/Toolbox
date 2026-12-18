@echo off
rem Restore app-icon.png from its base64 sidecar, then regenerate platform icons.
cd /d "%~dp0\.."

if exist app-icon.png (
  echo app-icon.png already exists - nothing to do.
  goto :done
)
if not exist app-icon.png.b64 (
  echo app-icon.png.b64 not found!
  exit /b 1
)

certutil -decode app-icon.png.b64 app-icon.png >nul
if errorlevel 1 (
  echo Decode failed!
  exit /b 1
)
echo app-icon.png restored.
echo Now run: npx tauri icon app-icon.png

:done
