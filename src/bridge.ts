import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { mockInvoke } from "./mock";

/** True inside the Tauri window; false in a plain browser (dev preview). */
export const isTauri: boolean =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/**
 * Call a Rust command. Outside the Tauri window the call goes to a small
 * simulation, so the UI can be developed with `npm run dev` alone.
 */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri) {
    return tauriInvoke<T>(command, args);
  }
  return mockInvoke<T>(command, args);
}

/**
 * Native folder/file picker (tauri-plugin-dialog). In the browser preview
 * there is no native dialog; the caller falls back to typed paths.
 */
export async function pickPath(kind: "file" | "folder" | "save"): Promise<string | null> {
  if (!isTauri) return null;
  const dialog = await import("@tauri-apps/plugin-dialog");
  if (kind === "folder") {
    const picked = await dialog.open({ directory: true, multiple: false });
    return typeof picked === "string" ? picked : null;
  }
  if (kind === "save") {
    return (await dialog.save()) ?? null;
  }
  const picked = await dialog.open({ multiple: false, directory: false });
  return typeof picked === "string" ? picked : null;
}
