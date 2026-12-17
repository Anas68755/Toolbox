import { defineConfig } from "vite";
import preact from "@preact/preset-vite";

// Tauri expects a fixed port and sets TAURI_ENV_* variables during builds.
export default defineConfig({
  plugins: [preact()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: "localhost" },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    // Tauri's web views (WebView2, WebKitGTK, WKWebView) are modern browsers,
    // so the output is left as-is and minified with Vite's built-in minifier.
    target: "esnext",
    minify: process.env.TAURI_ENV_DEBUG ? false : "oxc",
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
  },
});
