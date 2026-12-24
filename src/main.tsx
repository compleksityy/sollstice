import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "@fontsource-variable/inter";
import "@fontsource-variable/space-grotesk";
import "@fontsource-variable/jetbrains-mono";
import "./index.css";
import App from "./App";
import Island from "./island/Island";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { installDiagnostics } from "./lib/log";

// The overlay window and the main window share one bundle. The window label
// decides which interface mounts, so the transparent island never loads the
// main app's store, listeners or heavy UI.
let isOverlay = false;
try {
  isOverlay = "__TAURI_INTERNALS__" in window && getCurrentWindow().label === "overlay";
} catch {
  isOverlay = false;
}

// Structured diagnostics: clicks, uncaught errors and unhandled rejections are
// written to the Rust log (Settings → Diagnostics).
installDiagnostics(isOverlay ? "island" : "main");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary scope={isOverlay ? "island" : "main"}>{isOverlay ? <Island /> : <App />}</ErrorBoundary>
  </React.StrictMode>,
);
