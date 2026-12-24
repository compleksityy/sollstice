import { useCallback, useEffect, useRef, useState } from "react";
import { AlertTriangle, Check, Keyboard, Loader2, Play, RotateCcw, Trash2, X } from "lucide-react";
import { useStore } from "@/store";
import { call, errorMessage, on } from "@/lib/api";
import { prettyShortcut } from "@/lib/format";
import type { ShortcutReport, ShortcutStatus, ShortcutTestStart } from "@/lib/types";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

export const SHORTCUT_DEFAULTS: Record<string, string> = {
  hold_to_talk: "Ctrl+Alt",
  continuous_conversation: "Ctrl+Win",
  open_island: "Ctrl+Alt+Space",
  interrupt: "Ctrl+Alt+X",
  toggle_mic: "Ctrl+Alt+Shift+M",
  stop_task: "Ctrl+Alt+Shift+S",
  open_history: "Ctrl+Alt+H",
};

const ORDER = [
  "hold_to_talk",
  "continuous_conversation",
  "open_island",
  "interrupt",
  "toggle_mic",
  "stop_task",
  "open_history",
];

function Keys({ accelerator }: { accelerator: string }) {
  const parts = accelerator.split("+").map((p) => p.trim()).filter(Boolean);
  if (parts.length === 0) return <span className="text-[11px] text-muted-foreground">Not assigned</span>;
  return (
    <span className="flex flex-wrap items-center gap-1">
      {parts.map((part, i) => (
        <span key={`${part}-${i}`} className="flex items-center gap-1">
          {i > 0 && <span className="text-[10px] text-muted-foreground/50">+</span>}
          <kbd className="rounded-md border border-border bg-background/60 px-1.5 py-0.5 font-mono text-[10.5px] text-foreground">
            {part}
          </kbd>
        </span>
      ))}
    </span>
  );
}

function keyNameFromEvent(e: KeyboardEvent): string | null {
  const code = e.code || "";
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  switch (code) {
    case "Space":
      return "Space";
    case "Enter":
    case "NumpadEnter":
      return "Enter";
    case "Tab":
      return "Tab";
    case "Escape":
      return "Esc";
    case "Backspace":
      return "Backspace";
    case "Delete":
      return "Delete";
    case "Insert":
      return "Insert";
    case "Home":
      return "Home";
    case "End":
      return "End";
    case "PageUp":
      return "PageUp";
    case "PageDown":
      return "PageDown";
    case "ArrowLeft":
      return "Left";
    case "ArrowRight":
      return "Right";
    case "ArrowUp":
      return "Up";
    case "ArrowDown":
      return "Down";
    default:
      break;
  }
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  return null;
}

const MODIFIER_KEYS = ["Control", "Shift", "Alt", "Meta", "OS"];

/**
 * Record a new shortcut with the keyboard, or type it. While recording, the
 * Rust hook is suspended so pressing a combination never starts a capture.
 */
function ShortcutRecorder({
  status,
  onApply,
  onCancel,
}: {
  status: ShortcutStatus;
  onApply: (value: string) => Promise<void>;
  onCancel: () => void;
}) {
  const [candidate, setCandidate] = useState("");
  const [liveMods, setLiveMods] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const maxModsRef = useRef<string[]>([]);

  useEffect(() => {
    let ctrl = false;
    let alt = false;
    let shift = false;
    let win = false;
    let active = true;
    void call("set_shortcuts_suspended", { suspended: true }).catch(() => {});

    const mods = () => [ctrl && "Ctrl", alt && "Alt", shift && "Shift", win && "Win"].filter(Boolean) as string[];
    const track = () => {
      const list = mods();
      setLiveMods(list);
      if (list.length >= maxModsRef.current.length) maxModsRef.current = list;
    };
    const readMods = (e: KeyboardEvent) => {
      ctrl = e.ctrlKey;
      alt = e.altKey;
      shift = e.shiftKey;
      win = e.metaKey;
    };
    const onDown = (e: KeyboardEvent) => {
      if (!active) return;
      const target = e.target as HTMLElement | null;
      if (target && target.closest("[data-shortcut-manual]")) return;
      e.preventDefault();
      e.stopPropagation();
      readMods(e);
      if (MODIFIER_KEYS.includes(e.key)) {
        track();
        return;
      }
      if (["CapsLock", "ContextMenu", "Dead", "Process", "Unidentified", "AltGraph"].includes(e.key)) return;
      const keyName = keyNameFromEvent(e);
      track();
      if (!keyName) {
        setError("That key cannot be used in a shortcut. Use a letter, number, Space, arrows or a function key.");
        return;
      }
      const list = mods();
      if (!list.includes("Ctrl")) {
        setError("Every Sollstice shortcut must include Ctrl. Hold Ctrl with the other keys.");
        return;
      }
      setError(null);
      setCandidate([...list, keyName].join("+"));
    };
    const onUp = (e: KeyboardEvent) => {
      if (!active) return;
      const target = e.target as HTMLElement | null;
      if (target && target.closest("[data-shortcut-manual]")) return;
      if (MODIFIER_KEYS.includes(e.key)) {
        e.preventDefault();
        e.stopPropagation();
      }
      readMods(e);
      track();
    };
    window.addEventListener("keydown", onDown, true);
    window.addEventListener("keyup", onUp, true);
    return () => {
      active = false;
      window.removeEventListener("keydown", onDown, true);
      window.removeEventListener("keyup", onUp, true);
      void call("set_shortcuts_suspended", { suspended: false }).catch(() => {});
    };
  }, []);

  const useModifiersOnly = () => {
    const list = maxModsRef.current;
    if (list.length < 2) {
      setError("Modifier-only shortcuts need at least two modifiers. Hold them (for example Ctrl+Alt), then click this button.");
      return;
    }
    if (!list.includes("Ctrl")) {
      setError("Every Sollstice shortcut must include Ctrl.");
      return;
    }
    setError(null);
    setCandidate(list.join("+"));
  };

  const apply = async () => {
    const value = candidate.trim();
    if (!value) {
      setError(
        status.modifier_only
          ? "Press the keys, hold the modifiers and click “Use held modifiers”, or type the shortcut."
          : "Press a key combination first, or type the shortcut.",
      );
      return;
    }
    setSaving(true);
    await onApply(value);
    setSaving(false);
  };

  return (
    <div className="mt-3 rounded-xl border border-ember/35 bg-ember/[0.045] p-3.5">
      <div className="flex items-start justify-between gap-3">
        <div>
          <p className="label-mono text-[10px]">Record a shortcut for {status.label}</p>
          <p className="mt-1 text-[11.5px] leading-relaxed text-muted-foreground">
            {status.modifier_only
              ? "Hold the modifiers you want (for example Ctrl + Alt or Ctrl + Win), then click “Use held modifiers”. A third key cancels hold-to-talk, so keep hold shortcuts modifier-only."
              : "Hold Ctrl with any other modifiers and press one letter, number, Space, arrow or function key."}{" "}
            Sollstice pauses its global shortcuts while you record.
          </p>
        </div>
        <button
          type="button"
          onClick={onCancel}
          aria-label="Cancel recording"
          className="flex size-6 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
        >
          <X className="size-3.5" />
        </button>
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <span className="label-mono text-[10px]">Held now</span>
        {liveMods.length > 0 ? (
          liveMods.map((m) => (
            <kbd key={m} className="rounded-md border border-ember/40 bg-ember/10 px-1.5 py-0.5 font-mono text-[10.5px] text-foreground">
              {m}
            </kbd>
          ))
        ) : (
          <span className="text-[11px] text-muted-foreground">nothing</span>
        )}
      </div>

      <div className="mt-3 grid gap-2 sm:grid-cols-[1fr_auto] sm:items-center">
        <div className="flex items-center gap-2">
          <span className="label-mono shrink-0 text-[10px]">New shortcut</span>
          <Input
            data-shortcut-manual
            value={candidate}
            onChange={(e) => {
              setCandidate(e.target.value);
              setError(null);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void apply();
              }
            }}
            placeholder="Press keys, or type Ctrl+Alt+Shift+M"
            aria-label="New shortcut"
            spellCheck={false}
            className="h-8 font-mono text-[12px]"
          />
        </div>
        <div className="flex flex-wrap gap-2">
          {status.modifier_only && (
            <Button type="button" variant="outline" size="sm" onClick={useModifiersOnly} className="h-8 text-xs">
              Use held modifiers
            </Button>
          )}
          <Button
            type="button"
            size="sm"
            onClick={() => void apply()}
            disabled={saving || !candidate.trim()}
            className="h-8 gap-1.5 bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
          >
            {saving ? <Loader2 className="size-3.5 animate-spin" /> : <Check className="size-3.5" />}
            Apply
          </Button>
          <Button type="button" variant="ghost" size="sm" onClick={onCancel} className="h-8 text-xs">
            Cancel
          </Button>
        </div>
      </div>
      {error && (
        <p className="mt-2 flex items-start gap-1.5 text-[11.5px] leading-relaxed text-destructive" role="alert">
          <AlertTriangle className="mt-0.5 size-3.5 shrink-0" /> {error}
        </p>
      )}
      <p className="mt-2 text-[11px] leading-relaxed text-muted-foreground">
        Every Sollstice shortcut starts with Ctrl. Hold-to-talk and continuous conversation must use modifiers only. If a combination is
        already used by another Sollstice action or reserved by Windows, Sollstice tells you before applying it.
      </p>
    </div>
  );
}

export function ShortcutEditor() {
  const settings = useStore((s) => s.settings);
  const updateSettings = useStore((s) => s.updateSettings);
  const pushToast = useStore((s) => s.pushToast);

  const [report, setReport] = useState<ShortcutReport | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [recording, setRecording] = useState<string | null>(null);
  const [testing, setTesting] = useState<{ action: string; accelerator: string } | null>(null);
  const [testResult, setTestResult] = useState<{ action: string; ok: boolean; accelerator: string } | null>(null);
  const [restoringAll, setRestoringAll] = useState(false);
  const testingRef = useRef<{ action: string; accelerator: string } | null>(null);
  const testTimerRef = useRef<number | null>(null);

  const refreshReport = useCallback(async () => {
    try {
      const next = await call<ShortcutReport>("get_shortcut_status");
      setReport(next);
      setLoadError(null);
    } catch (e) {
      setLoadError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    void refreshReport();
  }, [refreshReport, settings?.shortcuts]);

  useEffect(() => {
    testingRef.current = testing;
  }, [testing]);

  useEffect(() => {
    let disposed = false;
    let off: (() => void) | undefined;
    void on<{ action: string; ok: boolean }>("shortcut:test_result", (p) => {
      if (disposed) return;
      const cur = testingRef.current;
      if (!cur || cur.action !== p.action) return;
      testingRef.current = null;
      setTesting(null);
      setTestResult({ action: p.action, ok: p.ok, accelerator: cur.accelerator });
      if (testTimerRef.current !== null) {
        window.clearTimeout(testTimerRef.current);
        testTimerRef.current = null;
      }
      pushToast(
        p.ok
          ? `Shortcut works: ${prettyShortcut(cur.accelerator)}`
          : `That was not ${prettyShortcut(cur.accelerator)}. Nothing was sent or changed. Try again.`,
        p.ok ? "success" : "error",
      );
    }).then((un) => {
      if (disposed) un();
      else off = un;
    });
    return () => {
      disposed = true;
      off?.();
      if (testTimerRef.current !== null) window.clearTimeout(testTimerRef.current);
    };
  }, [pushToast]);

  const saveShortcut = async (id: string, raw: string) => {
    const current = useStore.getState().settings;
    if (!current) return;
    const value = raw.trim();
    const saved = await updateSettings({ ...current, shortcuts: { ...current.shortcuts, [id]: value } });
    if (saved) {
      pushToast(value ? `Shortcut saved: ${prettyShortcut(value)}.` : "Shortcut removed.", "success");
      setRecording(null);
      await refreshReport();
    }
  };

  const restoreAll = async () => {
    const current = useStore.getState().settings;
    if (!current) return;
    setRestoringAll(true);
    const saved = await updateSettings({ ...current, shortcuts: { ...SHORTCUT_DEFAULTS } as unknown as typeof current.shortcuts });
    setRestoringAll(false);
    if (saved) {
      pushToast("All global shortcuts were restored to their defaults.", "success");
      setRecording(null);
      await refreshReport();
    }
  };

  const startTest = async (id: string) => {
    try {
      setTestResult(null);
      const started = await call<ShortcutTestStart>("test_shortcut", { action: id });
      const active = { action: started.action, accelerator: started.accelerator };
      testingRef.current = active;
      setTesting(active);
      pushToast(`Press ${prettyShortcut(started.accelerator)} now. Sollstice only tests it and does not run the action.`, "info");
      if (testTimerRef.current !== null) window.clearTimeout(testTimerRef.current);
      testTimerRef.current = window.setTimeout(() => {
        if (testingRef.current?.action === started.action) {
          testingRef.current = null;
          setTesting(null);
          pushToast("No keys were detected within 5 seconds. Try again.", "error");
        }
      }, (started.timeout_ms || 5000) + 500);
    } catch (e) {
      pushToast(errorMessage(e), "error");
    }
  };

  const shortcuts = report?.shortcuts ?? [];
  const ordered = [...shortcuts].sort((a, b) => ORDER.indexOf(a.id) - ORDER.indexOf(b.id));
  const hookActive = report?.hook_active ?? false;
  const allDefault = !!settings && ORDER.every((id) => settings.shortcuts[id as keyof typeof settings.shortcuts] === SHORTCUT_DEFAULTS[id]);

  return (
    <section className="rounded-2xl border border-border bg-card p-5">
      <div className="mb-4 flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-start gap-3">
          <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border border-border bg-secondary text-ember">
            <Keyboard className="size-4" strokeWidth={1.8} />
          </span>
          <div>
            <h2 className="font-display text-[16px] font-medium tracking-[-0.01em] text-foreground">Global shortcuts</h2>
            <p className="mt-1 max-w-2xl text-[12.5px] leading-relaxed text-muted-foreground">
              Work in every app while Sollstice runs in the background. One Windows keyboard hook handles hold-to-talk, the continuous
              toggle and the action chords without polling the keyboard.
            </p>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <span
            className={cn(
              "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-mono text-[10px]",
              hookActive ? "border-success/30 bg-success/8 text-success" : "border-destructive/35 bg-destructive/8 text-destructive",
            )}
          >
            {hookActive ? <Check className="size-3" /> : <AlertTriangle className="size-3" />}
            {hookActive ? "Keyboard hook active" : "Keyboard hook not active"}
          </span>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void refreshReport()}
            className="h-8 gap-1.5 text-xs"
          >
            Refresh status
          </Button>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void restoreAll()}
            disabled={allDefault || restoringAll || !!recording}
            className="h-8 gap-1.5 text-xs"
          >
            {restoringAll ? <Loader2 className="size-3.5 animate-spin" /> : <RotateCcw className="size-3.5" />}
            Restore defaults
          </Button>
        </div>
      </div>

      {loadError && (
        <p className="mb-3 rounded-xl border border-destructive/35 bg-destructive/8 px-3.5 py-2.5 text-[12px] leading-relaxed text-muted-foreground">
          Could not read the shortcut status: {loadError}
        </p>
      )}
      {report && !report.hook_active && (
        <p className="mb-3 flex items-start gap-2 rounded-xl border border-warning/35 bg-warning/8 px-3.5 py-2.5 text-[12px] leading-relaxed text-muted-foreground">
          <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
          {report.platform === "windows"
            ? "Windows did not start the keyboard hook, so global shortcuts are not registered. Restart Sollstice. If another security tool blocks hooks, allow Sollstice in that tool."
            : "Global shortcuts use a Windows keyboard hook and are available on Windows only."}
        </p>
      )}

      {!report ? (
        <div className="flex items-center gap-2 py-6 text-[12px] text-muted-foreground">
          <Loader2 className="size-3.5 animate-spin" /> Reading shortcut status…
        </div>
      ) : (
        <ul className="divide-y divide-border/60">
          {ordered.map((item) => {
            const isRecording = recording === item.id;
            const isTesting = testing?.action === item.id;
            const justTested = testResult?.action === item.id;
            const isDefault = (settings?.shortcuts[item.id as keyof typeof settings.shortcuts] ?? "") === SHORTCUT_DEFAULTS[item.id];
            const badge = !item.active
              ? { label: "Off", tone: "muted" as const }
              : item.error
                ? { label: "Needs attention", tone: "error" as const }
                : item.registered
                  ? { label: "Registered", tone: "ok" as const }
                  : { label: "Not registered", tone: "warn" as const };
            return (
              <li key={item.id} className="py-3.5 first:pt-0 last:pb-0">
                <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[13px] font-medium text-foreground">{item.label}</span>
                      {item.modifier_only && (
                        <span className="rounded border border-border px-1.5 py-0.5 font-mono text-[9.5px] uppercase tracking-wide text-muted-foreground">
                          modifiers only
                        </span>
                      )}
                      <span
                        className={cn(
                          "inline-flex items-center gap-1 rounded-full border px-2 py-0.5 font-mono text-[9.5px]",
                          badge.tone === "ok" && "border-success/30 bg-success/8 text-success",
                          badge.tone === "error" && "border-destructive/35 bg-destructive/8 text-destructive",
                          badge.tone === "warn" && "border-warning/35 bg-warning/8 text-warning",
                          badge.tone === "muted" && "border-border bg-background/40 text-muted-foreground",
                        )}
                      >
                        {badge.tone === "ok" ? <Check className="size-2.5" /> : badge.tone !== "muted" ? <AlertTriangle className="size-2.5" /> : null}
                        {badge.label}
                      </span>
                    </div>
                    <p className="mt-1 text-[12px] leading-relaxed text-muted-foreground">{item.description}</p>
                    <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1.5">
                      <Keys accelerator={item.accelerator} />
                      {item.active && item.accelerator !== item.accelerator.toUpperCase() && (
                        <span className="font-mono text-[10px] text-muted-foreground/70">{prettyShortcut(item.accelerator)}</span>
                      )}
                    </div>
                  </div>
                  <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => void startTest(item.id)}
                      disabled={!item.active || !!item.error || !report.hook_active || !!recording || (!!testing && !isTesting)}
                      className="h-8 gap-1.5 text-xs"
                      title="Test this shortcut without running its action"
                    >
                      {isTesting ? <Loader2 className="size-3.5 animate-spin" /> : <Play className="size-3.5" />}
                      {isTesting ? "Press it now…" : "Test"}
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => {
                        setRecording(isRecording ? null : item.id);
                        setTestResult(null);
                      }}
                      disabled={!!testing || (!!recording && !isRecording)}
                      className={cn("h-8 text-xs", isRecording && "border-ember/50 bg-ember/10")}
                    >
                      {isRecording ? "Recording…" : "Change"}
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      onClick={() => void saveShortcut(item.id, SHORTCUT_DEFAULTS[item.id] ?? "")}
                      disabled={isDefault || !!recording}
                      className="h-8 gap-1.5 text-xs text-muted-foreground"
                      title="Restore this shortcut's default"
                    >
                      <RotateCcw className="size-3.5" /> Default
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      onClick={() => void saveShortcut(item.id, "")}
                      disabled={!item.active || !!recording}
                      className="h-8 gap-1.5 text-xs text-muted-foreground hover:text-destructive"
                      title="Remove this shortcut"
                    >
                      <Trash2 className="size-3.5" /> Remove
                    </Button>
                  </div>
                </div>

                {justTested && (
                  <p
                    className={cn(
                      "mt-2 flex items-start gap-2 rounded-lg border px-2.5 py-2 text-[11.5px] leading-relaxed",
                      testResult?.ok
                        ? "border-success/30 bg-success/8 text-muted-foreground"
                        : "border-destructive/30 bg-destructive/8 text-muted-foreground",
                    )}
                  >
                    {testResult?.ok ? (
                      <Check className="mt-0.5 size-3.5 shrink-0 text-success" />
                    ) : (
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-destructive" />
                    )}
                    <span>
                      {testResult?.ok
                        ? `Test passed: ${prettyShortcut(testResult.accelerator)} was received by the global hook. The action was not run.`
                        : `Test did not match ${prettyShortcut(testResult?.accelerator ?? "")}. Press the exact combination within 5 seconds.`}
                    </span>
                  </p>
                )}
                {item.error && (
                  <p className="mt-2 flex items-start gap-2 rounded-lg border border-destructive/30 bg-destructive/8 px-2.5 py-2 text-[11.5px] leading-relaxed text-muted-foreground" role="alert">
                    <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-destructive" />
                    <span>
                      <span className="text-foreground">This shortcut is not active.</span> {item.error} Change it, remove it, or restore the
                      default.
                    </span>
                  </p>
                )}
                {item.warnings.length > 0 && !item.error && (
                  <ul className="mt-2 space-y-1">
                    {item.warnings.map((w) => (
                      <li
                        key={w}
                        className="flex items-start gap-2 rounded-lg border border-warning/25 bg-warning/[0.06] px-2.5 py-2 text-[11.5px] leading-relaxed text-muted-foreground"
                      >
                        <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                        <span>{w}</span>
                      </li>
                    ))}
                  </ul>
                )}
                {isRecording && (
                  <ShortcutRecorder
                    status={item}
                    onApply={(value) => saveShortcut(item.id, value)}
                    onCancel={() => setRecording(null)}
                  />
                )}
              </li>
            );
          })}
        </ul>
      )}

      <div className="mt-4 space-y-2 rounded-xl border border-border/70 bg-background/30 px-3.5 py-3 text-[11.5px] leading-relaxed text-muted-foreground">
        <p>
          <span className="text-foreground">Conflict choices.</span> The suggested defaults Ctrl+Alt+M (insert comment in Word,
          PowerPoint and Outlook) and Ctrl+Alt+S (split window in Word, stop playback in OneNote, Save all in Edge DevTools) collide with
          common apps, so Sollstice uses <span className="font-mono text-foreground">Ctrl+Alt+Shift+M</span> and{" "}
          <span className="font-mono text-foreground">Ctrl+Alt+Shift+S</span> for those two actions. Ctrl+Alt+Space stays the open/expand
          shortcut; Visual Studio uses it for completion mode, so Sollstice takes priority while it runs. If you still prefer the suggested
          combinations, assign them here; Sollstice shows the conflict warning.
        </p>
        <p>
          <span className="text-foreground">How hold and tap work.</span> Hold-to-talk arms for {report?.hold_arm_ms ?? 160} ms before
          the microphone opens. A third key during that window cancels the hold and runs the full chord (for example Ctrl+Alt+Space). If
          a key-up is missed (for example while Windows switches desktops), a 20 ms watchdog clears the held state so no shortcut stays
          stuck. Ctrl+Win only toggles when you press and release it without another key, so Windows virtual-desktop shortcuts still
          work. On keyboards where Ctrl+Alt acts as AltGr, choose another hold chord.
        </p>
        <p>
          <span className="text-foreground">Testing.</span> Test asks for the exact combination and reports whether the Windows hook
          received it. The real action is suppressed during a test, so nothing is recorded, sent or stopped.
        </p>
      </div>
    </section>
  );
}
