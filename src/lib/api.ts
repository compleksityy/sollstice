import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { logCommandFailure } from "./log";

/** True when running inside the Tauri desktop shell (where the Rust backend exists). */
export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    throw new Error("Sollstice's desktop runtime is not available in a web browser.");
  }
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    // Every failed backend command is recorded (argument values are never
    // logged, only their names). The error still reaches the calling screen.
    logCommandFailure(
      command,
      errorMessage(err),
      args && command !== "log_frontend_event" ? Object.keys(args) : undefined,
    );
    throw err;
  }
}

export async function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  return listen<T>(event, (e) => handler(e.payload));
}

/** Send an app-wide event to every window (used to drive the island overlay). */
export async function emitEvent(event: string, payload?: unknown): Promise<void> {
  if (!isTauri()) return;
  try {
    const { emit } = await import("@tauri-apps/api/event");
    await emit(event, payload);
  } catch {
    /* the overlay may not exist in tests */
  }
}

export function errorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object") {
    const maybe = err as { message?: unknown; error?: unknown };
    if (typeof maybe.message === "string") return maybe.message;
    if (typeof maybe.error === "string") return maybe.error;
    try {
      return JSON.stringify(err);
    } catch {
      return "Something went wrong.";
    }
  }
  return "Something went wrong.";
}

/** Thin wrappers around the native window controls (used by the custom title bar). */
export const nativeWindow = {
  async minimize() {
    if (!isTauri()) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().minimize();
  },
  async toggleMaximize(): Promise<boolean> {
    if (!isTauri()) return false;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const win = getCurrentWindow();
    await win.toggleMaximize();
    return win.isMaximized();
  },
  async isMaximized(): Promise<boolean> {
    if (!isTauri()) return false;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    return getCurrentWindow().isMaximized();
  },
  async close() {
    if (!isTauri()) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().close();
  },
};
