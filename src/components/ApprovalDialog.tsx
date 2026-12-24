import { useState } from "react";
import { Info, ShieldAlert, ShieldCheck } from "lucide-react";
import { useStore } from "@/store";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

function prettyArgs(value: unknown): string {
  if (value == null) return "{}";
  if (typeof value === "string") {
    try {
      return JSON.stringify(JSON.parse(value), null, 2);
    } catch {
      return value;
    }
  }
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}

/** A blocking, global approval dialog. Shown wherever the user is in the app. */
export function ApprovalDialog() {
  const approvals = useStore((s) => s.approvals);
  const resolveApproval = useStore((s) => s.resolveApproval);
  const [busy, setBusy] = useState<"approve" | "deny" | null>(null);
  const request = approvals[0] ?? null;

  const decide = async (approved: boolean) => {
    if (!request || busy) return;
    setBusy(approved ? "approve" : "deny");
    await resolveApproval(request.request_id, approved);
    setBusy(null);
  };

  return (
    <Dialog
      open={!!request}
      onOpenChange={(open) => {
        // Closing by X, overlay click or Escape counts as a denial.
        if (!open && request) void decide(false);
      }}
    >
      {request && (
        <DialogContent
          showCloseButton={false}
          onPointerDownOutside={(e) => e.preventDefault()}
          className="max-w-[560px] gap-0 overflow-hidden border-border bg-card p-0 shadow-2xl"
        >
          <div className="border-b border-border/70 bg-ember/[0.06] px-6 pb-4 pt-5">
            <div className="mb-3 flex items-center gap-2">
              <span className="flex size-8 items-center justify-center rounded-lg border border-ember/30 bg-ember/10 text-ember">
                <ShieldAlert className="size-4" />
              </span>
              <span className="label-mono text-ember">Action needs your approval</span>
            </div>
            <DialogHeader className="gap-1.5 text-left">
              <DialogTitle className="font-display text-[22px] font-semibold leading-tight tracking-[-0.02em]">
                {request.title}
              </DialogTitle>
              <DialogDescription className="text-[14px] leading-relaxed text-foreground">
                {request.summary}
              </DialogDescription>
            </DialogHeader>
          </div>

          <div className="space-y-4 px-6 py-5">
            <div className="flex items-start gap-2.5 rounded-xl border border-border/80 bg-secondary/50 px-3.5 py-3 text-[12.5px] leading-relaxed text-muted-foreground">
              <Info className="mt-0.5 size-3.5 shrink-0 text-warning" />
              <span>{request.risk}</span>
            </div>
            <div>
              <p className="label-mono mb-1.5 text-[10px]">Exact request · {request.name}</p>
              <pre className="scrollbar-thin max-h-40 overflow-auto rounded-xl border border-border/80 bg-background/60 p-3 font-mono text-[11.5px] leading-relaxed text-foreground">
                {prettyArgs(request.arguments)}
              </pre>
            </div>
            <p className="flex items-center gap-1.5 text-[11px] text-muted-foreground">
              <ShieldCheck className="size-3.5 text-success" />
              Sollstice is paused and cannot continue until you choose. It cannot bypass this dialog.
            </p>
          </div>

          <DialogFooter className="flex-row items-center justify-between gap-2 border-t border-border/70 bg-background/40 px-6 py-4 sm:justify-between">
            <span className="hidden font-mono text-[10px] text-muted-foreground/70 sm:block">
              Esc = deny
            </span>
            <div className="flex flex-1 flex-row justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                disabled={!!busy}
                onClick={() => void decide(false)}
                className="min-w-[96px]"
              >
                {busy === "deny" ? "Denying…" : "Deny"}
              </Button>
              <Button
                type="button"
                disabled={!!busy}
                onClick={() => void decide(true)}
                className="min-w-[140px] bg-ember font-semibold text-[#1c1209] hover:bg-ember/90"
              >
                {busy === "approve" ? "Approving…" : "Approve once"}
              </Button>
            </div>
          </DialogFooter>
        </DialogContent>
      )}
    </Dialog>
  );
}
