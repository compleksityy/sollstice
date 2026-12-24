import { useState, type ComponentType } from "react";
import {
  AppWindow,
  BookmarkPlus,
  Check,
  ChevronDown,
  Command,
  ExternalLink,
  FilePenLine,
  FileText,
  FolderOpen,
  Keyboard,
  Loader2,
  MonitorUp,
  MousePointer2,
  MousePointerClick,
  Search,
  ShieldX,
  TriangleAlert,
  Wrench,
} from "lucide-react";
import type { Message } from "@/lib/types";
import { cn } from "@/lib/utils";

type IconType = ComponentType<{ className?: string; strokeWidth?: number }>;

const TOOL_META: Record<string, { label: string; icon: IconType }> = {
  get_screen_context: { label: "Checked desktop context", icon: MonitorUp },
  move_mouse: { label: "Moved the pointer", icon: MousePointer2 },
  click: { label: "Mouse click", icon: MousePointerClick },
  type_text: { label: "Typed text", icon: Keyboard },
  press_key: { label: "Pressed a key", icon: Command },
  open_application: { label: "Opened an application", icon: AppWindow },
  open_url: { label: "Opened a link", icon: ExternalLink },
  list_directory: { label: "Listed a folder", icon: FolderOpen },
  read_file: { label: "Read a file", icon: FileText },
  write_file: { label: "Changed a file", icon: FilePenLine },
  remember: { label: "Saved a memory", icon: BookmarkPlus },
  search_memory: { label: "Searched memories", icon: Search },
};

function prettyJson(value: unknown): string {
  if (typeof value === "string") {
    try {
      return JSON.stringify(JSON.parse(value), null, 2);
    } catch {
      return value;
    }
  }
  try {
    return JSON.stringify(value, null, 2) ?? "";
  } catch {
    return String(value);
  }
}

export function ToolCard({ message }: { message: Message }) {
  const [open, setOpen] = useState(false);
  const name = message.tool_name ?? "tool";
  const meta = TOOL_META[name] ?? { label: "Used a tool", icon: Wrench };
  const Icon = meta.icon;
  const status = message.meta.status ?? "running";
  const running = status === "running";
  const denied = status === "denied" || !!message.meta.denied;
  const failed = status === "error" || (message.meta.ok === false && !denied);
  const summary = message.meta.summary ?? "";
  const args = message.meta.arguments;

  const hasDetails = args !== undefined || (!!message.content && !running);

  return (
    <div
      className={cn(
        "animate-sollstice-rise overflow-hidden rounded-xl border bg-card/60 transition-colors",
        denied ? "border-warning/35" : failed ? "border-destructive/35" : "border-border/80",
      )}
    >
      <button
        type="button"
        onClick={() => hasDetails && setOpen((v) => !v)}
        aria-expanded={hasDetails ? open : undefined}
        className={cn(
          "flex w-full items-center gap-3 px-3 py-2.5 text-left",
          hasDetails && "hover:bg-accent/40",
        )}
      >
        <span
          className={cn(
            "flex size-7 shrink-0 items-center justify-center rounded-lg border",
            denied
              ? "border-warning/30 bg-warning/10 text-warning"
              : failed
                ? "border-destructive/30 bg-destructive/10 text-destructive"
                : "border-border bg-secondary text-ember",
          )}
        >
          <Icon className="size-3.5" strokeWidth={1.9} />
        </span>
        <span className="min-w-0 flex-1">
          <span className="flex items-baseline gap-2">
            <span className="text-[12.5px] font-medium text-foreground">{meta.label}</span>
            <span className="truncate font-mono text-[10px] text-muted-foreground/70">{name}</span>
          </span>
          <span className="mt-0.5 block truncate text-xs text-muted-foreground">
            {running ? "Working…" : summary || (denied ? "You denied this action." : failed ? "The tool returned an error." : "Done.")}
          </span>
        </span>
        <span className="flex shrink-0 items-center gap-1.5">
          {running && <Loader2 className="size-3.5 animate-spin text-ember" aria-label="Running" />}
          {!running && !failed && !denied && <Check className="size-3.5 text-success" aria-label="Succeeded" />}
          {failed && <TriangleAlert className="size-3.5 text-destructive" aria-label="Failed" />}
          {denied && <ShieldX className="size-3.5 text-warning" aria-label="Denied" />}
          {hasDetails && (
            <ChevronDown className={cn("size-3.5 text-muted-foreground transition-transform", open && "rotate-180")} />
          )}
        </span>
      </button>
      {open && hasDetails && (
        <div className="space-y-3 border-t border-border/70 bg-background/40 px-3 py-3">
          {args !== undefined && (
            <div>
              <p className="label-mono mb-1.5 text-[10px]">Arguments</p>
              <pre className="scrollbar-thin max-h-44 overflow-auto rounded-lg border border-border/70 bg-secondary/60 p-2.5 font-mono text-[11px] leading-relaxed text-secondary-foreground">
                {prettyJson(args)}
              </pre>
            </div>
          )}
          {!!message.content && !running && (
            <div>
              <p className="label-mono mb-1.5 text-[10px]">{denied ? "Response to the model" : "Result"}</p>
              <pre className="scrollbar-thin max-h-56 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-border/70 bg-secondary/60 p-2.5 font-mono text-[11px] leading-relaxed text-secondary-foreground">
                {message.content}
              </pre>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
