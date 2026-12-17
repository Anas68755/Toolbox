#!/usr/bin/env bash
# Ultimate Toolbox: build + run in one command (Linux/macOS).
# Builds the UI (vite) and starts the release app with the UI embedded —
# no dev server / localhost needed.
set -e
cd "$(dirname "$0")"

if ! command -v cargo >/dev/null 2>&1; then
  echo "[X] Rust was not found. Install it from https://rustup.rs first." >&2
  exit 1
fi
if ! command -v npm >/dev/null 2>&1; then
  echo "[X] Node.js/npm was not found. Install it from https://nodejs.org first." >&2
  exit 1
fi

if [ ! -d node_modules ]; then
  echo "[1/2] Installing front-end dependencies (one time)..."
  npm install
fi

echo "[2/2] Building the UI and compiling the app (first run takes a few minutes)..."
npm run app
