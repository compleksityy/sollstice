import { useEffect, useMemo, useState, type ComponentType, type ReactNode } from "react";
import {
  Activity,
  AlertTriangle,
  Check,
  Cloud,
  Copy,
  FolderOpen,
  Info,
  Loader2,
  RefreshCw,
  ScrollText,
  ShieldCheck,
  Terminal,
  Wand2,
} from "lucide-react";
import { useStore } from "@/store";
import { call, errorMessage } from "@/lib/api";
import type { DiagCheck, LogEntry, LogInfo } from "@/lib/types";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

function DiagCard({
  icon: Icon,
  title,
  description,
  children,
  actions,
}: {
  icon: ComponentType<{ className?: string; strokeWidth?: number }>;
  title: string;
  description?: string;
  children: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <section className="rounded-2xl border border-border bg-card p-5">
      <div className="mb-4 flex items-start justify-between gap-3">
        <div className="flex items-start gap-3">
          <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border border-border bg-secondary text-ember">
            <Icon className="size-4" strokeWidth={1.8} />
          </span>
          <div>
            <h2 className="font-display text-[16px] font-medium tracking-[-0.01em] text-foreground">{title}</h2>
            {description && <p className="mt-1 max-w-2xl text-[12.5px] leading-relaxed text-muted-foreground">{description}</p>}
          </div>
        </div>
        {actions}
      </div>
      {children}
    </section>
  );
}

function diagTone(status: DiagCheck["status"]): string {
  switch (status) {
    case "ok":
      return "border-success/35 bg-success/8 text-success";
    case "warn":
      return "border-warning/40 bg-warning/8 text-warning";
    case "error":
      return "border-destructive/40 bg-destructive/8 text-destructive";
    default:
      return "border-border bg-secondary/60 text-muted-foreground";
  }
}

function DiagStatusIcon({ status }: { status: DiagCheck["status"] }) {
  if (status === "ok") return <Check className="size-4" />;
  if (status === "warn" || status === "error") return <AlertTriangle className="size-4" />;
  return <Info className="size-4" />;
}

function groupDescription(group: string): string {
  switch (group) {
    case "App":
      return "Storage and the local database.";
    case "AI":
      return "Provider, model availability and connections. Each row says whether it is local or needs the internet.";
    case "Voice":
      return "Speech recognition, voices and optional cloud keys.";
    case "Desktop":
      return "Global shortcuts, the Dynamic Island window, screen capture and startup.";
    case "Tools":
      return "Tool approvals and failed tool runs.";
    case "Memory":
      return "Desktop context, long-term memory and what is shared with a cloud provider.";
    default:
      return "Diagnostics for this part of Sollstice.";
  }
}

const LOG_LEVEL_TONE: Record<string, string> = {
  debug: "border-border text-muted-foreground",
  info: "border-info/35 bg-info/8 text-info",
  warn: "border-warning/40 bg-warning/8 text-warning",
  error: "border-destructive/40 bg-destructive/8 text-destructive",
};

type LogLevelFilter = "all" | "info" | "warn" | "error" | "debug";

function logTime(ts: string): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts;
  return d.toLocaleTimeString([], { hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

/**
 * Live view of the structured diagnostic log: startup, button presses, failed
 * commands, API errors, plugin failures, voice pipeline events and unexpected
 * exceptions. Newest entries come first.
 */
function LogViewer() {
  const [entries, setEntries] = useState<LogEntry[]>([]);
  const [info, setInfo] = useState<LogInfo | null>(null);
  const [level, setLevel] = useState<LogLevelFilter>("all");
  const [category, setCategory] = useState("all");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const load = async () => {
    setLoading(true);
    try {
      const [next, nextInfo] = await Promise.all([
        call<LogEntry[]>("get_diagnostic_logs", { limit: 500 }),
        call<LogInfo>("get_log_info"),
      ]);
      setEntries(next);
      setInfo(nextInfo);
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const categories = useMemo(() => Array.from(new Set(entries.map((e) => e.category))).sort(), [entries]);
  const visible = useMemo(
    () =>
      entries
        .filter((e) => (level === "all" || e.level === level) && (category === "all" || e.category === category))
        .slice()
        .reverse(),
    [entries, level, category],
  );

  const copy = async () => {
    const text = visible
      .slice()
      .reverse()
      .map((e) => `${e.ts} ${e.level.toUpperCase()} [${e.category}] ${e.message}${e.detail ? ` — ${e.detail}` : ""}`)
      .join("\n");
    try {
      await navigator.clipboard.writeText(text || "(no log entries)");
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setError("The clipboard is not available. Use “Open log folder” instead.");
    }
  };

  const openFolder = async () => {
    try {
      await call("open_log_folder");
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  return (
    <DiagCard
      icon={ScrollText}
      title="Activity log"
      description="Structured record of startup and shutdown, button presses, failed commands, API errors, plugin failures, voice pipeline events and unexpected exceptions. Stored on this PC only; secrets are never logged."
      actions={
        <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
          <Button type="button" variant="outline" size="sm" onClick={() => void load()} disabled={loading} className="h-8 gap-1.5 text-xs">
            {loading ? <Loader2 className="size-3.5 animate-spin" /> : <RefreshCw className="size-3.5" />}
            Refresh
          </Button>
          <Button type="button" variant="outline" size="sm" onClick={() => void copy()} disabled={visible.length === 0} className="h-8 gap-1.5 text-xs">
            {copied ? <Check className="size-3.5 text-success" /> : <Copy className="size-3.5" />}
            {copied ? "Copied" : "Copy"}
          </Button>
          <Button type="button" variant="outline" size="sm" onClick={() => void openFolder()} className="h-8 gap-1.5 text-xs">
            <FolderOpen className="size-3.5" /> Open log folder
          </Button>
        </div>
      }
    >
      <div className="mb-3 flex flex-wrap items-center gap-2">
        <Select value={level} onValueChange={(v) => setLevel(v as LogLevelFilter)}>
          <SelectTrigger className="h-8 w-[150px] text-[12px]" aria-label="Filter log by level">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="all">All levels</SelectItem>
            <SelectItem value="error">Errors</SelectItem>
            <SelectItem value="warn">Warnings</SelectItem>
            <SelectItem value="info">Info</SelectItem>
            <SelectItem value="debug">Debug</SelectItem>
          </SelectContent>
        </Select>
        <Select value={category} onValueChange={setCategory}>
          <SelectTrigger className="h-8 w-[170px] text-[12px]" aria-label="Filter log by category">
            <SelectValue />
          </SelectTrigger>
          <SelectContent className="max-h-[280px]">
            <SelectItem value="all">All categories</SelectItem>
            {categories.map((c) => (
              <SelectItem key={c} value={c}>
                {c}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <span className="text-[11.5px] text-muted-foreground">
          {visible.length} of {entries.length} {entries.length === 1 ? "entry" : "entries"} · newest first
        </span>
      </div>
      {info?.write_error && (
        <p className="mb-3 rounded-lg border border-warning/40 bg-warning/8 px-3 py-2 text-[11.5px] leading-relaxed text-warning">
          The log file could not be written: {info.write_error}. Entries below are still available in memory.
        </p>
      )}
      {error && (
        <p className="mb-3 rounded-lg border border-destructive/35 bg-destructive/8 px-3 py-2 text-[11.5px] leading-relaxed text-destructive">
          {error}
        </p>
      )}
      <div className="scrollbar-thin max-h-[440px] space-y-1 overflow-y-auto rounded-xl border border-border/70 bg-background/40 p-2">
        {visible.length === 0 ? (
          <p className="px-2 py-6 text-center text-[12px] text-muted-foreground">
            {loading ? "Loading log…" : "No log entries match these filters. Press Refresh to load the newest entries."}
          </p>
        ) : (
          visible.map((e) => (
            <div key={e.seq} className="rounded-lg px-2.5 py-1.5 font-mono text-[10.5px] leading-relaxed hover:bg-secondary/50">
              <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                <span className="text-muted-foreground/80">{logTime(e.ts)}</span>
                <span
                  className={cn(
                    "rounded border px-1.5 py-px text-[9px] uppercase tracking-[0.05em]",
                    LOG_LEVEL_TONE[e.level] ?? LOG_LEVEL_TONE.info,
                  )}
                >
                  {e.level}
                </span>
                <span className="rounded border border-border px-1.5 py-px text-[9px] text-muted-foreground">{e.category}</span>
                <span className="min-w-0 flex-1 basis-60 break-words text-foreground/90">{e.message}</span>
              </div>
              {e.detail && <p className="mt-0.5 whitespace-pre-wrap break-words pl-1 text-muted-foreground/80">{e.detail}</p>}
            </div>
          ))
        )}
      </div>
      {info?.file && (
        <p className="mt-2 truncate font-mono text-[10px] text-muted-foreground" title={info.file}>
          Log file: {info.file}
        </p>
      )}
    </DiagCard>
  );
}

export default function DiagnosticsTab() {
  const diagnostics = useStore((s) => s.diagnostics);
  const loading = useStore((s) => s.diagnosticsLoading);
  const runDiagnostics = useStore((s) => s.runDiagnostics);

  // Run once when the page is opened. Nothing is polled; the button re-runs.
  useEffect(() => {
    if (!diagnostics && !loading) void runDiagnostics();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const groups: string[] = [];
  diagnostics?.checks.forEach((c) => {
    if (!groups.includes(c.group)) groups.push(c.group);
  });
  const overall = diagnostics?.overall;
  const overallText =
    overall === "ok"
      ? "Everything Sollstice checked looks healthy."
      : overall === "warn"
        ? "Sollstice works, but a few things need attention."
        : overall === "error"
          ? "One or more problems stop part of Sollstice from working."
          : "No diagnostics have run yet.";
  const overallTone =
    overall === "ok"
      ? "border-success/35 bg-success/8"
      : overall === "warn"
        ? "border-warning/40 bg-warning/8"
        : overall === "error"
          ? "border-destructive/40 bg-destructive/8"
          : "border-border bg-card";

  return (
    <>
      <DiagCard
        icon={Activity}
        title="Self-diagnostics"
        description="Checks dependencies, model availability, connections, speech, permissions, shortcuts and recent errors. Runs only when you open this page or press the button."
        actions={
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void runDiagnostics()}
            disabled={loading}
            className="h-8 shrink-0 gap-1.5 text-xs"
          >
            {loading ? <Loader2 className="size-3.5 animate-spin" /> : <RefreshCw className="size-3.5" />}
            Run diagnostics
          </Button>
        }
      >
        <div className={`flex items-start gap-2.5 rounded-xl border px-3.5 py-3 text-[12.5px] leading-relaxed ${overallTone}`}>
          {overall === "ok" ? (
            <Check className="mt-0.5 size-4 shrink-0 text-success" />
          ) : overall === "warn" || overall === "error" ? (
            <AlertTriangle className={`mt-0.5 size-4 shrink-0 ${overall === "error" ? "text-destructive" : "text-warning"}`} />
          ) : (
            <Info className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
          )}
          <div className="min-w-0 flex-1">
            <p className="font-medium text-foreground">{loading && !diagnostics ? "Running diagnostics…" : overallText}</p>
            {diagnostics && (
              <p className="mt-0.5 font-mono text-[10.5px] text-muted-foreground">
                Last run {new Date(diagnostics.generated_at).toLocaleString()} · {diagnostics.checks.length} checks
              </p>
            )}
          </div>
        </div>
      </DiagCard>

      <LogViewer />

      {groups.map((group) => (
        <DiagCard key={group} icon={ShieldCheck} title={group} description={groupDescription(group)}>
          <div className="space-y-2.5">
            {diagnostics?.checks
              .filter((c) => c.group === group)
              .map((c) => (
                <div key={c.id} className="flex items-start gap-3 rounded-xl border border-border/70 bg-background/40 px-3.5 py-3">
                  <span className={`mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-lg border ${diagTone(c.status)}`}>
                    <DiagStatusIcon status={c.status} />
                  </span>
                  <div className="min-w-0 flex-1">
                    <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-[12.5px] font-medium text-foreground">
                      {c.title}
                      <span
                        className={`rounded-full border px-1.5 py-0 font-mono text-[9px] uppercase tracking-[0.05em] ${
                          c.scope === "cloud"
                            ? "border-warning/40 text-warning"
                            : c.scope === "cloud-optional"
                              ? "border-border text-muted-foreground"
                              : "border-success/35 text-success"
                        }`}
                      >
                        {c.scope === "local" ? "This PC" : c.scope === "cloud" ? "Internet" : "Optional cloud"}
                      </span>
                      {c.status === "off" && (
                        <span className="font-mono text-[9.5px] uppercase tracking-[0.05em] text-muted-foreground">Off</span>
                      )}
                    </p>
                    <p className="mt-1 text-[12px] leading-relaxed text-muted-foreground">{c.detail}</p>
                    {c.fix && (
                      <p className="mt-1.5 flex items-start gap-1.5 text-[12px] leading-relaxed text-foreground/90">
                        <Wand2 className="mt-0.5 size-3.5 shrink-0 text-ember" />
                        <span>
                          <span className="text-muted-foreground">Suggested fix: </span>
                          {c.fix}
                        </span>
                      </p>
                    )}
                  </div>
                </div>
              ))}
          </div>
        </DiagCard>
      ))}

      {diagnostics && (
        <DiagCard
          icon={Terminal}
          title="Tools and permissions"
          description="Every tool the model can request, with its group and approval level. Switch terminal and code tools on in Intelligence."
        >
          <div className="grid gap-1.5 sm:grid-cols-2">
            {diagnostics.tools.map((t) => (
              <div
                key={t.name}
                className="flex items-start justify-between gap-2 rounded-lg border border-border/60 bg-background/40 px-2.5 py-2"
              >
                <div className="min-w-0">
                  <p className="font-mono text-[11px] text-foreground">{t.name}</p>
                  <p className="mt-0.5 text-[11px] leading-snug text-muted-foreground">{t.description}</p>
                  {t.note && <p className="mt-0.5 text-[10.5px] leading-snug text-warning/90">{t.note}</p>}
                </div>
                <span
                  className={`shrink-0 rounded-full border px-1.5 py-0.5 font-mono text-[9px] uppercase tracking-[0.05em] ${
                    !t.enabled
                      ? "border-border text-muted-foreground"
                      : t.approval === "always"
                        ? "border-warning/45 text-warning"
                        : t.approval === "auto"
                          ? "border-success/35 text-success"
                          : t.approval === "policy"
                            ? "border-border text-foreground"
                            : "border-success/35 text-success"
                  }`}
                  title={
                    !t.enabled
                      ? "Off"
                      : t.approval === "always"
                        ? "Always asks for approval"
                        : t.approval === "auto"
                          ? "Auto-Allow Permissions approves routine calls of this tool without a dialog"
                          : t.approval === "policy"
                            ? "Asks according to Privacy settings"
                            : "No approval needed"
                  }
                >
                  {!t.enabled
                    ? "off"
                    : t.approval === "always"
                      ? "always asks"
                      : t.approval === "auto"
                        ? "auto"
                        : t.approval === "policy"
                          ? "privacy"
                          : "read-only"}
                </span>
              </div>
            ))}
          </div>
        </DiagCard>
      )}

      {diagnostics && (
        <DiagCard
          icon={Cloud}
          title="What is local and what uses the internet"
          description="Sollstice is local-first. These lists are generated from the current configuration."
        >
          <div className="grid gap-4 sm:grid-cols-2">
            <div>
              <p className="label-mono mb-2 flex items-center gap-1.5 text-[10px] text-success">
                <ShieldCheck className="size-3.5" /> Stays on this PC
              </p>
              <ul className="space-y-1.5 text-[12px] leading-relaxed text-muted-foreground">
                {diagnostics.local_services.map((s) => (
                  <li key={s} className="flex items-start gap-1.5">
                    <Check className="mt-0.5 size-3.5 shrink-0 text-success" /> {s}
                  </li>
                ))}
              </ul>
            </div>
            <div>
              <p className="label-mono mb-2 flex items-center gap-1.5 text-[10px] text-warning">
                <Cloud className="size-3.5" /> Needs internet (optional)
              </p>
              <ul className="space-y-1.5 text-[12px] leading-relaxed text-muted-foreground">
                {diagnostics.cloud_services.map((s) => (
                  <li key={s} className="flex items-start gap-1.5">
                    <Cloud className="mt-0.5 size-3.5 shrink-0 text-warning" /> {s}
                  </li>
                ))}
              </ul>
            </div>
          </div>
        </DiagCard>
      )}

      {diagnostics && diagnostics.recent_errors.length > 0 && (
        <DiagCard
          icon={AlertTriangle}
          title="Recent application errors"
          description="The newest problems recorded by Sollstice on this PC. Messages never include API keys or passwords."
        >
          <div className="space-y-1.5">
            {diagnostics.recent_errors.map((e) => (
              <div
                key={e.id}
                className="flex items-start gap-2.5 rounded-lg border border-border/60 bg-background/40 px-3 py-2 text-[12px]"
              >
                <span className="mt-0.5 shrink-0 rounded border border-border px-1.5 font-mono text-[9.5px] uppercase tracking-[0.05em] text-muted-foreground">
                  {e.kind}
                </span>
                <div className="min-w-0 flex-1">
                  <p className="break-words text-foreground/90">{e.message}</p>
                  <p className="mt-0.5 font-mono text-[10px] text-muted-foreground">{new Date(e.created_at).toLocaleString()}</p>
                </div>
              </div>
            ))}
          </div>
        </DiagCard>
      )}
    </>
  );
}
