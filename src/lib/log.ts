// Frontend half of Sollstice's structured diagnostics.
//
// Every call is fire-and-forget and never throws: logging must not break the
// interface it is observing. Entries are stored in the Rust ring buffer and in
// `<app data>/logs/sollstice.log`, and appear under Settings → Diagnostics.
import { invoke } from "@tauri-apps/api/core";

type LogLevel = "debug" | "info" | "warn" | "error";

function runtimeAvailable(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function clip(value: string, max: number): string {
  return value.length > max ? `${value.slice(0, max - 1)}…` : value;
}

function send(level: LogLevel, category: string, message: string, detail?: string): void {
  if (!runtimeAvailable()) return;
  try {
    void invoke("log_frontend_event", {
      level,
      category,
      message: clip(message, 380),
      detail: detail ? clip(detail, 1400) : null,
    }).catch(() => {});
  } catch {
    /* logging must never surface as an error */
  }
}

/** A user interaction worth recording (button press, navigation, shortcut). */
export function logUi(action: string, detail?: string): void {
  send("info", "ui", action, detail);
}

/** A failure in the interface. */
export function logFrontendError(message: string, detail?: string, category = "frontend"): void {
  send("error", category, message, detail);
}

/** A Tauri command rejected. Secrets and large payloads are never included. */
export function logCommandFailure(command: string, error: string, argKeys?: string[]): void {
  const keys = argKeys && argKeys.length ? ` [args: ${argKeys.join(", ")}]` : "";
  send("error", "command", `Command failed: ${command}`, `${clip(error, 900)}${keys}`);
}

/** Record an application event from the UI (for example a voice state change). */
export function logEvent(level: LogLevel, category: string, message: string, detail?: string): void {
  send(level, category, message, detail);
}

function describeTarget(target: EventTarget | null): { label: string; role: string; state: string; disabled: boolean } | null {
  if (!(target instanceof Element)) return null;
  const el = target.closest(
    'button,[role="button"],[role="switch"],[role="tab"],[role="checkbox"],[role="combobox"],[role="menuitem"],[role="option"],a[href],summary',
  );
  if (!el) return null;
  const text = (el.getAttribute("aria-label") || el.getAttribute("title") || (el as HTMLElement).innerText || "")
    .trim()
    .replace(/\s+/g, " ")
    .slice(0, 80);
  if (!text) return null;
  const role = el.getAttribute("role") || el.tagName.toLowerCase();
  const checked = el.getAttribute("aria-checked");
  const state = checked !== null ? ` checked=${checked}` : "";
  const disabled = (el as HTMLButtonElement).disabled === true || el.getAttribute("aria-disabled") === "true";
  return { label: text, role, state, disabled };
}

function pageLabel(): string {
  const active = document.querySelector('[aria-current="page"]');
  const text = active?.textContent?.trim().replace(/\s+/g, " ").slice(0, 30);
  return text ? ` page=${text}` : "";
}

let installed = false;

/**
 * Install global diagnostics: click interactions, uncaught errors and
 * unhandled promise rejections. Safe to call once per window.
 */
export function installDiagnostics(scope: "main" | "island"): void {
  if (installed || typeof window === "undefined") return;
  installed = true;
  logEvent("info", "app", `${scope === "island" ? "Island overlay" : "Main window"} loaded`);

  document.addEventListener(
    "click",
    (event) => {
      try {
        const info = describeTarget(event.target);
        if (!info) return;
        const detail = `${info.role}${info.disabled ? " disabled" : ""}${info.state}${scope === "main" ? pageLabel() : ""}`;
        logUi(`${scope === "island" ? "Island: " : ""}click "${info.label}"`, detail);
      } catch {
        /* ignore */
      }
    },
    true,
  );

  window.addEventListener("error", (event) => {
    const where = event.filename ? `${event.filename}:${event.lineno}:${event.colno}` : undefined;
    logFrontendError(`Uncaught error: ${event.message || "unknown error"}`, where);
  });

  window.addEventListener("unhandledrejection", (event) => {
    const reason: unknown = event.reason;
    let message = "Unhandled promise rejection";
    let detail: string | undefined;
    if (reason instanceof Error) {
      message = `Unhandled rejection: ${reason.message}`;
      detail = reason.stack?.slice(0, 1200);
    } else if (typeof reason === "string") {
      message = `Unhandled rejection: ${reason}`;
    }
    logFrontendError(message, detail);
  });
}
