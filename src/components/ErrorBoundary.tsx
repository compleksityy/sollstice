import { Component, type ErrorInfo, type ReactNode } from "react";
import { AlertTriangle, RotateCw } from "lucide-react";
import { logFrontendError } from "@/lib/log";

interface Props {
  children: ReactNode;
  /** Window that owns this tree; shown in the recovery card and the log. */
  scope: "main" | "island";
}

interface State {
  error: Error | null;
}

/**
 * Catches rendering errors so a broken view shows a recovery card instead of
 * an empty window, and writes the failure to the diagnostic log.
 */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: unknown): State {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    logFrontendError(
      `Interface error (${this.props.scope}): ${error.message}`,
      [error.stack, info.componentStack].filter(Boolean).join("\n").slice(0, 1400),
    );
  }

  private reset = () => {
    this.setState({ error: null });
  };

  render() {
    if (!this.state.error) return this.props.children;
    const compact = this.props.scope === "island";
    return (
      <div
        role="alert"
        className={
          compact
            ? "flex h-full w-full flex-col items-center justify-center gap-1.5 rounded-full bg-background px-4 text-center text-foreground"
            : "flex h-full items-center justify-center bg-background p-8 text-foreground"
        }
      >
        <div className={compact ? "flex items-center gap-1.5" : "w-full max-w-lg rounded-2xl border border-border bg-card p-7"}>
          <span
            className={
              compact
                ? "flex size-7 shrink-0 items-center justify-center rounded-full border border-destructive/35 bg-destructive/10 text-destructive"
                : "mb-4 flex size-10 items-center justify-center rounded-xl border border-destructive/35 bg-destructive/10 text-destructive"
            }
          >
            <AlertTriangle className={compact ? "size-3.5" : "size-5"} />
          </span>
          <div className={compact ? "text-left" : "contents"}>
            <p className={compact ? "text-[11px] font-medium leading-tight" : "label-mono mb-2"}>
              {compact ? "Island hit an error" : "Interface problem"}
            </p>
            {!compact && (
              <>
                <h1 className="font-display text-[24px] font-semibold tracking-[-0.025em]">This screen ran into a problem.</h1>
                <p className="mt-2 text-sm leading-relaxed text-muted-foreground">
                  Sollstice is still running and your chats, memories and settings are safe. The details were written to Settings →
                  Diagnostics. Try the screen again, or reload the window.
                </p>
                <pre className="scrollbar-thin mt-4 max-h-[140px] overflow-auto whitespace-pre-wrap rounded-xl border border-border bg-background/60 p-3.5 font-mono text-[11.5px] leading-relaxed text-muted-foreground">
                  {this.state.error.message}
                </pre>
              </>
            )}
            <div className={compact ? "mt-1" : "mt-4 flex flex-wrap gap-2"}>
              <button
                type="button"
                onClick={this.reset}
                className={
                  compact
                    ? "rounded-full border border-border px-2 py-0.5 text-[10px] text-muted-foreground hover:text-foreground"
                    : "inline-flex h-9 items-center gap-2 rounded-lg bg-ember px-3.5 text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
                }
              >
                Try again
              </button>
              {!compact && (
                <button
                  type="button"
                  onClick={() => window.location.reload()}
                  className="inline-flex h-9 items-center gap-2 rounded-lg border border-border px-3.5 text-xs font-medium text-foreground hover:bg-accent"
                >
                  <RotateCw className="size-3.5" /> Reload window
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    );
  }
}
