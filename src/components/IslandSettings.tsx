import { useCallback, useEffect, useState } from "react";
import { AppWindow, Check, Loader2, Monitor, RefreshCw, Rocket, Eye } from "lucide-react";
import { useStore } from "@/store";
import { call, errorMessage } from "@/lib/api";
import type { IslandMonitor, OverlayGeometry, OverlaySettings } from "@/lib/types";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

const POSITIONS: { value: OverlaySettings["position"]; label: string }[] = [
  { value: "top-center", label: "Top centre (default)" },
  { value: "top-left", label: "Top left" },
  { value: "top-right", label: "Top right" },
  { value: "bottom-center", label: "Bottom centre" },
  { value: "bottom-left", label: "Bottom left" },
  { value: "bottom-right", label: "Bottom right" },
  { value: "center", label: "Screen centre" },
];

function Row({
  title,
  description,
  children,
  stacked,
}: {
  title: string;
  description?: string;
  children?: React.ReactNode;
  stacked?: boolean;
}) {
  return (
    <div
      className={cn(
        "border-b border-border/60 py-3.5 first:pt-0 last:border-b-0 last:pb-0",
        stacked ? "space-y-3" : "flex items-start justify-between gap-5",
      )}
    >
      <div className="min-w-0">
        <p className="text-[13px] font-medium text-foreground">{title}</p>
        {description && <p className="mt-1 text-[12px] leading-relaxed text-muted-foreground">{description}</p>}
      </div>
      {children && (stacked ? <div>{children}</div> : <div className="shrink-0">{children}</div>)}
    </div>
  );
}

export function IslandSettings() {
  const settings = useStore((s) => s.settings);
  const updateSettings = useStore((s) => s.updateSettings);
  const pushToast = useStore((s) => s.pushToast);

  const [monitors, setMonitors] = useState<IslandMonitor[]>([]);
  const [monitorError, setMonitorError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [savedAt, setSavedAt] = useState<number | null>(null);
  const [geometry, setGeometry] = useState<OverlayGeometry | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [refreshTick, setRefreshTick] = useState(0);

  const overlay = settings?.overlay;

  const refreshMonitors = useCallback(async () => {
    try {
      const list = await call<IslandMonitor[]>("list_island_monitors");
      setMonitors(list);
      setMonitorError(null);
    } catch (e) {
      setMonitorError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    void refreshMonitors();
  }, [refreshMonitors, refreshTick]);

  if (!settings || !overlay) return null;

  const patch = async (p: Partial<OverlaySettings>) => {
    const current = useStore.getState().settings;
    if (!current) return;
    setSaving(true);
    const saved = await updateSettings({ ...current, overlay: { ...current.overlay, ...p } });
    setSaving(false);
    if (saved) setSavedAt(Date.now());
  };

  const showIslandNow = async () => {
    setPreviewing(true);
    try {
      // `reveal` asks the island to come back even while a fullscreen app is
      // in front, because the user pressed "Show island now" on purpose.
      const geo = await call<OverlayGeometry>("overlay_set_view", { view: "collapsed", show: true, reveal: true });
      setGeometry(geo);
      pushToast(
        geo.visible
          ? `Island shown on ${geo.monitor} at ${geo.x}, ${geo.y} (${geo.width}×${geo.height} px).`
          : "The island is turned off. Turn on “Show the Dynamic Island” first.",
        geo.visible ? "success" : "info",
      );
    } catch (e) {
      pushToast(errorMessage(e), "error");
    } finally {
      setPreviewing(false);
    }
  };

  const monitorValue = ["primary", "cursor", ...monitors.map((m) => String(m.index))].includes(overlay.monitor)
    ? overlay.monitor
    : "primary";

  const opacity = overlay.opacity;
  const collapseSeconds = overlay.auto_collapse_seconds;

  return (
    <div className="space-y-5">
      <section className="rounded-2xl border border-border bg-card p-5">
        <div className="mb-4 flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-start gap-3">
            <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border border-border bg-secondary text-ember">
              <AppWindow className="size-4" strokeWidth={1.8} />
            </span>
            <div>
              <h2 className="font-display text-[16px] font-medium tracking-[-0.01em] text-foreground">Dynamic Island overlay</h2>
              <p className="mt-1 max-w-2xl text-[12.5px] leading-relaxed text-muted-foreground">
                Sollstice's primary interface is a small, transparent, always-on-top island that floats above other windows. It is created
                as a non-activable overlay, so clicking it never takes keyboard focus from your app. Changes save at once and apply
                immediately.
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2">
            {saving ? (
              <span className="inline-flex items-center gap-1.5 font-mono text-[10.5px] text-muted-foreground">
                <Loader2 className="size-3.5 animate-spin" /> Saving…
              </span>
            ) : savedAt ? (
              <span className="inline-flex items-center gap-1.5 font-mono text-[10.5px] text-success">
                <Check className="size-3.5" /> Applied
              </span>
            ) : null}
            <Button type="button" variant="outline" size="sm" onClick={() => void showIslandNow()} disabled={previewing} className="h-8 gap-1.5 text-xs">
              {previewing ? <Loader2 className="size-3.5 animate-spin" /> : <Eye className="size-3.5" />}
              Show island now
            </Button>
          </div>
        </div>

        <Row
          title="Show the Dynamic Island"
          description="When off, the island hides and Sollstice opens as a normal window with the tray icon still available."
        >
          <Switch checked={overlay.enabled} onCheckedChange={(v) => void patch({ enabled: v })} aria-label="Show the Dynamic Island" />
        </Row>

        <div className="grid gap-x-6 gap-y-1 md:grid-cols-2 md:divide-x md:divide-border/70">
          <div className="md:pr-6">
            <Row title="Position on screen" description="The classic top-centre spot sits at the top of the display, clear of taskbars." stacked>
              <Select value={overlay.position} onValueChange={(v) => void patch({ position: v as OverlaySettings["position"] })}>
                <SelectTrigger className="h-9 w-full text-[13px]" aria-label="Island position">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {POSITIONS.map((p) => (
                    <SelectItem key={p.value} value={p.value}>
                      {p.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </Row>

            <Row title="Size" description="Controls the floating logo and the expanded panel width." stacked>
              <Select value={overlay.size} onValueChange={(v) => void patch({ size: v as OverlaySettings["size"] })}>
                <SelectTrigger className="h-9 w-full text-[13px]" aria-label="Island size">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="compact">Compact</SelectItem>
                  <SelectItem value="standard">Standard (default)</SelectItem>
                  <SelectItem value="large">Large</SelectItem>
                </SelectContent>
              </Select>
            </Row>

            <Row title="Startup behaviour" description="What opens when Sollstice starts or you sign in to Windows." stacked>
              <Select value={overlay.startup_view} onValueChange={(v) => void patch({ startup_view: v as OverlaySettings["startup_view"] })}>
                <SelectTrigger className="h-9 w-full text-[13px]" aria-label="Startup view">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="island">Island only (default)</SelectItem>
                  <SelectItem value="full">Island and the full Sollstice window</SelectItem>
                </SelectContent>
              </Select>
            </Row>
          </div>

          <div className="md:pl-6">
            <Row
              title="Display"
              description="Multi-monitor setups use each display's own origin and DPI scale. “Under the cursor” follows the display with the mouse pointer."
              stacked
            >
              <div className="flex items-center gap-2">
                <Select value={monitorValue} onValueChange={(v) => void patch({ monitor: v })}>
                  <SelectTrigger className="h-9 min-w-0 flex-1 text-[13px]" aria-label="Island display">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="primary">Primary display{monitors.find((m) => m.primary) ? ` (${monitors.find((m) => m.primary)?.width}×${monitors.find((m) => m.primary)?.height})` : ""}</SelectItem>
                    <SelectItem value="cursor">Display under the mouse cursor</SelectItem>
                    {monitors.map((m) => (
                      <SelectItem key={m.index} value={String(m.index)}>
                        {m.label}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Button
                  type="button"
                  variant="outline"
                  size="icon"
                  className="size-9 shrink-0"
                  onClick={() => setRefreshTick((n) => n + 1)}
                  aria-label="Refresh display list"
                  title="Refresh display list"
                >
                  <RefreshCw className="size-3.5" />
                </Button>
              </div>
              <div className="mt-2 rounded-lg border border-border/70 bg-background/40 px-2.5 py-2 font-mono text-[10.5px] leading-relaxed text-muted-foreground">
                {monitorError ? (
                  <span className="text-destructive">{monitorError}</span>
                ) : monitors.length === 0 ? (
                  "Reading displays…"
                ) : (
                  <>
                    {monitors.length} {monitors.length === 1 ? "display" : "displays"} detected:{" "}
                    {monitors.map((m) => `${m.width}×${m.height} @ ${Math.round(m.scale_factor * 100)}%${m.primary ? " (primary)" : ""}`).join(" · ")}
                  </>
                )}
              </div>
            </Row>

            <Row title="Opacity" description="How solid the island surface looks over your apps." stacked>
              <div className="flex items-center gap-3">
                <Slider
                  value={[opacity]}
                  min={40}
                  max={100}
                  step={1}
                  onValueChange={([v]) => v !== undefined && void patch({ opacity: v })}
                  aria-label="Island opacity"
                  className="min-w-0 flex-1"
                />
                <span className="w-10 shrink-0 text-right font-mono text-[11px] text-muted-foreground">{opacity}%</span>
              </div>
            </Row>

            <Row title="Animations" description="Full uses smooth expand, pulse and audio bars; subtle shortens them; off removes motion." stacked>
              <Select value={overlay.animations} onValueChange={(v) => void patch({ animations: v as OverlaySettings["animations"] })}>
                <SelectTrigger className="h-9 w-full text-[13px]" aria-label="Island animations">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="full">Full (default)</SelectItem>
                  <SelectItem value="subtle">Subtle</SelectItem>
                  <SelectItem value="off">Off</SelectItem>
                </SelectContent>
              </Select>
            </Row>
          </div>
        </div>

        <div className="mt-1">
          <Row title="Keep the island above other windows" description="Always-on-top. Turn off to let other windows cover the island.">
            <Switch checked={overlay.always_on_top} onCheckedChange={(v) => void patch({ always_on_top: v })} aria-label="Always on top" />
          </Row>

          <Row
            title="Collapse automatically"
            description={`After Sollstice finishes (idle, no active conversation), the expanded island folds back into the logo after ${collapseSeconds} seconds.`}
          >
            <Switch checked={overlay.auto_collapse} onCheckedChange={(v) => void patch({ auto_collapse: v })} aria-label="Collapse automatically" />
          </Row>
          {overlay.auto_collapse && (
            <Row title="Auto-collapse delay" description="Seconds of quiet before the island folds back." stacked>
              <div className="flex items-center gap-3">
                <Slider
                  value={[collapseSeconds]}
                  min={3}
                  max={30}
                  step={1}
                  onValueChange={([v]) => v !== undefined && void patch({ auto_collapse_seconds: v })}
                  aria-label="Auto-collapse delay"
                  className="min-w-0 flex-1"
                />
                <span className="w-12 shrink-0 text-right font-mono text-[11px] text-muted-foreground">{collapseSeconds} s</span>
              </div>
            </Row>
          )}

          <Row
            title="Launch at Windows startup"
            description="Starts Sollstice in the background when you sign in. Sollstice adds one entry to your Windows startup apps. Turn off to remove it."
          >
            <Switch checked={overlay.launch_at_startup} onCheckedChange={(v) => void patch({ launch_at_startup: v })} aria-label="Launch at Windows startup" />
          </Row>
        </div>
      </section>

      <section className="rounded-2xl border border-border bg-card p-5">
        <div className="flex items-start gap-3">
          <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border border-border bg-secondary text-ember">
            <Monitor className="size-4" strokeWidth={1.8} />
          </span>
          <div className="min-w-0">
            <h2 className="font-display text-[16px] font-medium tracking-[-0.01em] text-foreground">How the island behaves</h2>
            <ul className="mt-2 space-y-1.5 text-[12px] leading-relaxed text-muted-foreground">
              <li className="flex items-start gap-2">
                <Rocket className="mt-0.5 size-3.5 shrink-0 text-ember" />
                <span>
                  <span className="text-foreground">States.</span> Idle shows the floating logo. Listening expands with a live microphone
                  indicator. As words are recognised, the live transcript replaces it. While the model works, a subtle thinking animation
                  plays. Spoken replies show moving audio bars. Desktop tools show their name and arguments as task progress. Problems
                  appear as a clear error card with a shortcut to the full window.
                </span>
              </li>
              <li className="flex items-start gap-2">
                <Rocket className="mt-0.5 size-3.5 shrink-0 text-ember" />
                <span>
                  <span className="text-foreground">Geometry.</span> Rust chooses the monitor, converts the selected size to physical pixels
                  with that display's DPI scale, and anchors the window to the chosen corner. The island stays inside the display bounds
                  even on small or mixed-DPI setups.
                </span>
              </li>
              <li className="flex items-start gap-2">
                <Rocket className="mt-0.5 size-3.5 shrink-0 text-ember" />
                <span>
                  <span className="text-foreground">Background.</span> Closing the main window hides it; Sollstice keeps running in the island
                  and the tray icon. Use the tray menu or the shortcut for “Interrupt” and “Stop task” to stay in control. Quit Sollstice from
                  the tray or Settings → General.
                </span>
              </li>
            </ul>
            {geometry && (
              <p className="mt-3 font-mono text-[10.5px] text-muted-foreground/80">
                Last placement: {geometry.monitor} · origin {geometry.x}, {geometry.y} · {geometry.width}×{geometry.height} px · DPI{" "}
                {Math.round(geometry.scale_factor * 100)}% · view {geometry.view}
              </p>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
