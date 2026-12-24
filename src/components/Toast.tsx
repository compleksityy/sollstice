import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import { useStore } from "@/store";
import { cn } from "@/lib/utils";

export function Toast() {
  const toast = useStore((s) => s.toast);
  const clearToast = useStore((s) => s.clearToast);
  if (!toast) return null;
  const Icon = toast.tone === "error" ? AlertCircle : toast.tone === "success" ? CheckCircle2 : Info;
  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed inset-x-0 bottom-6 z-[120] flex justify-center px-4"
    >
      <div
        className={cn(
          "pointer-events-auto flex max-w-[560px] animate-sollstice-rise items-start gap-2.5 rounded-xl border bg-card px-3.5 py-2.5 text-[13px] leading-relaxed text-foreground shadow-2xl",
          toast.tone === "error" ? "border-destructive/40" : toast.tone === "success" ? "border-success/40" : "border-border",
        )}
      >
        <Icon
          className={cn(
            "mt-0.5 size-4 shrink-0",
            toast.tone === "error" ? "text-destructive" : toast.tone === "success" ? "text-success" : "text-ember",
          )}
        />
        <span className="min-w-0 flex-1">{toast.text}</span>
        <button
          type="button"
          onClick={clearToast}
          aria-label="Dismiss notification"
          className="-mr-1 mt-0.5 flex size-5 shrink-0 items-center justify-center rounded text-muted-foreground hover:bg-accent hover:text-foreground"
        >
          <X className="size-3.5" />
        </button>
      </div>
    </div>
  );
}
