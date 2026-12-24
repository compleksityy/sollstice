import { Terminal } from "lucide-react";

/** Shown if the UI is opened in a plain web browser with no Tauri backend. */
export function RuntimeGate() {
  return (
    <div className="flex h-full items-center justify-center bg-background p-8 text-foreground">
      <div className="w-full max-w-lg rounded-2xl border border-border bg-card p-8">
        <img src="/brand/sollstice-logo-primary.svg" alt="Sollstice" className="mb-6 h-8 w-auto dark:block" />
        <p className="label-mono mb-2">Desktop runtime required</p>
        <h1 className="font-display text-2xl font-semibold tracking-tight">This is Sollstice's interface, without its engine.</h1>
        <p className="mt-3 text-sm leading-relaxed text-muted-foreground">
          Sollstice's AI, screen capture, voice and desktop control run in a local Rust backend inside the Tauri desktop shell. A
          plain browser tab has no access to them, so this preview shows no fake data.
        </p>
        <div className="mt-5 flex items-start gap-2.5 rounded-xl border border-border bg-background/60 p-3.5 font-mono text-xs text-muted-foreground">
          <Terminal className="mt-0.5 size-4 shrink-0 text-ember" />
          <div>
            <p className="text-foreground">npm install</p>
            <p className="mt-1 text-foreground">npm run tauri:dev</p>
          </div>
        </div>
        <p className="mt-4 text-xs leading-relaxed text-muted-foreground">
          Then open Sollstice as a desktop window. See <span className="font-mono">README.md</span> for prerequisites: Rust, Node.js,
          Visual Studio C++ build tools, WebView2 and Ollama.
        </p>
      </div>
    </div>
  );
}
