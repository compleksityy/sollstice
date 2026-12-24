import { useEffect, useState } from "react";
import {
  AlertTriangle,
  AppWindow,
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  BookmarkPlus,
  Check,
  Command,
  ExternalLink,
  FolderOpen,
  History,
  Info,
  Keyboard,
  Loader2,
  MousePointer2,
  MousePointerClick,
  RefreshCw,
  ScanEye,
  Settings2,
  Sparkles,
  X,
} from "lucide-react";
import { useStore } from "@/store";
import { formatClock, formatDuration, relativeTime, truncate } from "@/lib/format";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Markdown } from "@/components/Markdown";
import { PageHeader, SectionLabel } from "@/components/layout/PageHeader";

const QUICK_QUESTIONS = [
  "Describe this screen and what I can do next.",
  "What errors or warnings are visible?",
  "Where should I click to continue?",
  "Summarise the main content in five bullets.",
];

function actionIcon(kind: string) {
  switch (true) {
    case kind.includes("screen_capture"):
      return ScanEye;
    case kind.includes("screen_analysis"):
      return Sparkles;
    case kind === "click":
      return MousePointerClick;
    case kind === "move_mouse":
      return MousePointer2;
    case kind === "type_text":
      return Keyboard;
    case kind === "press_key":
      return Command;
    case kind === "open_application":
      return AppWindow;
    case kind === "open_url":
      return ExternalLink;
    case kind === "read_file" || kind === "write_file":
      return FolderOpen;
    default:
      return History;
  }
}

export function ComputerPage() {
  const settings = useStore((s) => s.settings);
  const ollama = useStore((s) => s.ollama);
  const capture = useStore((s) => s.capture);
  const captureLoading = useStore((s) => s.captureLoading);
  const analysis = useStore((s) => s.analysis);
  const analysisLoading = useStore((s) => s.analysisLoading);
  const analysisError = useStore((s) => s.analysisError);
  const actions = useStore((s) => s.actions);
  const uiBusy = useStore((s) => s.uiBusy);

  const captureScreen = useStore((s) => s.captureScreen);
  const analyzeScreen = useStore((s) => s.analyzeScreen);
  const runUiAction = useStore((s) => s.runUiAction);
  const refreshActions = useStore((s) => s.refreshActions);
  const addMemory = useStore((s) => s.addMemory);
  const setPage = useStore((s) => s.setPage);
  const newChat = useStore((s) => s.newChat);
  const setDraft = useStore((s) => s.setDraft);
  const setComposerUseScreen = useStore((s) => s.setComposerUseScreen);

  const [question, setQuestion] = useState("");
  const [x, setX] = useState(0);
  const [y, setY] = useState(0);
  const [typeText, setTypeText] = useState("");
  const [keyCombo, setKeyCombo] = useState("");
  const [appName, setAppName] = useState("notepad");
  const [url, setUrl] = useState("");
  const [result, setResult] = useState<{ ok: boolean; summary: string; output: string } | null>(null);
  const [memorySaved, setMemorySaved] = useState(false);

  const screenAllowed = settings?.privacy.allow_screen_capture ?? true;
  const maxW = capture?.width ?? 3840;
  const maxH = capture?.height ?? 2160;

  const chatModel = settings?.ai.model?.trim() ?? "";
  const modelInfo = ollama?.models.find((m) => m.name === chatModel) ?? null;
  const configuredVision = settings?.ai.vision_model?.trim() ?? "";
  const visionModelName = configuredVision || (modelInfo?.supports_vision ? chatModel : "");
  const visionReady = !!visionModelName;

  useEffect(() => {
    void refreshActions();
  }, [refreshActions]);

  useEffect(() => {
    if (capture) {
      setX(capture.cursor.x);
      setY(capture.cursor.y);
    }
  }, [capture?.captured_at]); // eslint-disable-line react-hooks/exhaustive-deps

  const clampX = (value: number) => Math.max(0, Math.min(Math.round(Number.isFinite(value) ? value : 0), maxW - 1));
  const clampY = (value: number) => Math.max(0, Math.min(Math.round(Number.isFinite(value) ? value : 0), maxH - 1));

  const doAction = async (kind: string, args: Record<string, unknown>) => {
    setResult(null);
    const res = await runUiAction(kind, args);
    if (res) setResult({ ok: res.ok, summary: res.summary, output: res.output });
  };

  const doCapture = async () => {
    setMemorySaved(false);
    await captureScreen();
  };

  const ask = async (text?: string) => {
    const q = (text ?? question).trim();
    if (text !== undefined) setQuestion(text);
    setMemorySaved(false);
    await analyzeScreen(q);
  };

  const continueInChat = () => {
    const q = question.trim() || "Let's talk about what's on my screen.";
    newChat();
    setDraft(q);
    setComposerUseScreen(true);
    setPage("home");
  };

  const saveAnalysisMemory = async () => {
    if (!analysis) return;
    const ok = await addMemory(truncate(analysis.answer, 1200), "note");
    if (ok) setMemorySaved(true);
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        eyebrow="Computer · See, decide, act"
        title="Computer"
        description="Look at your screen with a local vision model, then act on it — by hand here, or through the agent with your approval."
        actions={
          <Button type="button" variant="outline" size="sm" onClick={() => setPage("settings")} className="h-8 gap-1.5 text-xs">
            <Settings2 className="size-3.5" /> AI settings
          </Button>
        }
      />

      <div className="scrollbar-thin min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[1180px] space-y-5 px-8 py-6">
          {!screenAllowed && (
            <div className="flex flex-wrap items-center gap-2.5 rounded-xl border border-warning/35 bg-warning/8 px-4 py-3 text-[13px] text-muted-foreground">
              <AlertTriangle className="size-4 shrink-0 text-warning" />
              <span className="flex-1">Screen access is turned off in Settings → Privacy. Capture and analysis are paused until you enable it.</span>
              <Button type="button" size="xs" variant="outline" className="h-7" onClick={() => setPage("settings")}>
                Open privacy settings
              </Button>
            </div>
          )}

          <div className="grid gap-5 xl:grid-cols-12">
            {/* Vision / capture */}
            <section className="flex flex-col rounded-2xl border border-border bg-card p-4 xl:col-span-7">
              <div className="mb-3.5 flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-center gap-3">
                  <span className="flex size-9 items-center justify-center rounded-xl border border-border bg-secondary text-ember">
                    <ScanEye className="size-[18px]" strokeWidth={1.8} />
                  </span>
                  <div>
                    <h2 className="font-display text-[16px] font-medium tracking-[-0.01em]">Screen vision</h2>
                    <p className="mt-0.5 font-mono text-[10.5px] text-muted-foreground">
                      {capture ? `${capture.width}×${capture.height} · ${capture.monitor_name}` : "Primary display · not captured yet"}
                    </p>
                  </div>
                </div>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() => void doCapture()}
                  disabled={captureLoading || !screenAllowed}
                  className="h-8 gap-1.5 text-xs"
                >
                  {captureLoading ? <Loader2 className="size-3.5 animate-spin" /> : <RefreshCw className="size-3.5" />}
                  {capture ? "Capture again" : "Capture screen"}
                </Button>
              </div>

              <div className="relative aspect-[16/10] w-full overflow-hidden rounded-xl border border-border bg-[#060709]">
                {capture ? (
                  <>
                    <img src={capture.preview} alt="Screenshot of the primary display" className="size-full object-contain" draggable={false} />
                    <div className="pointer-events-none absolute left-3 top-3 flex flex-wrap gap-1.5">
                      <span className="rounded-md border border-white/10 bg-black/65 px-2 py-1 font-mono text-[10px] text-white/85 backdrop-blur-sm">
                        {capture.width}×{capture.height}
                      </span>
                      <span className="rounded-md border border-white/10 bg-black/65 px-2 py-1 font-mono text-[10px] text-white/85 backdrop-blur-sm">
                        {formatClock(capture.captured_at)}
                      </span>
                    </div>
                    <div className="pointer-events-none absolute inset-x-0 bottom-0 flex items-center gap-2 bg-gradient-to-t from-black/85 via-black/55 to-transparent px-3 pb-2.5 pt-8 text-[11px] text-white/85">
                      <AppWindow className="size-3.5 shrink-0" />
                      <span className="shrink-0 font-medium">{capture.active_window.app || "Desktop"}</span>
                      <span className="min-w-0 flex-1 truncate text-white/60">{capture.active_window.title || "No active window title"}</span>
                      <span className="shrink-0 font-mono text-[10px] text-white/60">
                        pointer {capture.cursor.x}, {capture.cursor.y}
                      </span>
                    </div>
                  </>
                ) : (
                  <div className="flex size-full flex-col items-center justify-center px-6 text-center">
                    <span className="mb-3 flex size-12 items-center justify-center rounded-2xl border border-border bg-secondary text-ember">
                      <ScanEye className="size-5" strokeWidth={1.7} />
                    </span>
                    <p className="font-display text-[17px] font-medium tracking-[-0.01em] text-foreground">See what Sollstice sees</p>
                    <p className="mt-1.5 max-w-sm text-[12.5px] leading-relaxed text-muted-foreground">
                      Capture your primary display to preview it, ask a vision model about it, or pick coordinates for the direct controls below.
                    </p>
                    <Button
                      type="button"
                      size="sm"
                      onClick={() => void doCapture()}
                      disabled={captureLoading || !screenAllowed}
                      className="mt-4 h-8 gap-1.5 bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
                    >
                      {captureLoading ? <Loader2 className="size-3.5 animate-spin" /> : <ScanEye className="size-3.5" />}
                      {captureLoading ? "Capturing…" : "Capture my screen"}
                    </Button>
                  </div>
                )}
                {captureLoading && (
                  <div className="absolute inset-0 flex flex-col items-center justify-center gap-2.5 bg-background/75 backdrop-blur-[2px]">
                    <Loader2 className="size-5 animate-spin text-ember" />
                    <p className="font-mono text-[11px] text-muted-foreground">Capturing the primary display…</p>
                    {settings?.privacy.hide_window_on_capture && (
                      <p className="text-[11px] text-muted-foreground/70">Sollstice leaves itself out of the screenshot so the app behind it is visible.</p>
                    )}
                  </div>
                )}
              </div>

              <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1.5 text-[11px] leading-relaxed text-muted-foreground">
                <span className="inline-flex items-center gap-1.5">
                  <Info className="size-3.5 shrink-0" />
                  Captured only when you click Capture or Analyse. Never on a timer.
                </span>
                {capture && capture.monitors.length > 1 && (
                  <span className="font-mono text-[10.5px] text-muted-foreground/70">
                    {capture.monitors.length} displays detected · primary is captured
                  </span>
                )}
              </div>
            </section>

            {/* Ask about screen */}
            <section className="flex flex-col rounded-2xl border border-border bg-card p-4 xl:col-span-5">
              <div className="mb-3.5 flex items-start justify-between gap-3">
                <div>
                  <p className="label-mono mb-1.5">Vision model</p>
                  <h2 className="font-display text-[16px] font-medium tracking-[-0.01em]">Ask about this screen</h2>
                </div>
                <span
                  className={cn(
                    "mt-1 inline-flex max-w-[190px] items-center gap-1.5 truncate rounded-full border px-2.5 py-1 font-mono text-[10px]",
                    visionReady ? "border-border text-muted-foreground" : "border-warning/35 text-warning",
                  )}
                  title={visionModelName || "No vision model configured"}
                >
                  <span className={cn("size-1.5 shrink-0 rounded-full", visionReady ? "bg-success" : "bg-warning")} />
                  <span className="truncate">{visionModelName || "Not configured"}</span>
                </span>
              </div>

              <div className="mb-2.5 flex flex-wrap gap-1.5">
                {QUICK_QUESTIONS.map((q) => (
                  <button
                    key={q}
                    type="button"
                    disabled={analysisLoading || captureLoading || !screenAllowed}
                    onClick={() => void ask(q)}
                    className="rounded-lg border border-border/80 bg-background/40 px-2 py-1 text-[11px] text-muted-foreground transition-colors hover:border-ember/40 hover:text-foreground disabled:opacity-50"
                  >
                    {q.length > 36 ? `${q.slice(0, 34)}…` : q}
                  </button>
                ))}
              </div>

              <Textarea
                value={question}
                onChange={(e) => setQuestion(e.target.value)}
                placeholder="Describe this screen, or ask where to click…"
                rows={3}
                disabled={analysisLoading}
                className="min-h-[80px] resize-none bg-background/50 text-[13px] leading-relaxed"
                aria-label="Question about your screen"
              />

              {!visionReady && (
                <div className="mt-2.5 flex items-start gap-2 rounded-lg border border-warning/30 bg-warning/8 px-3 py-2 text-[11.5px] leading-relaxed text-muted-foreground">
                  <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                  <span className="flex-1">
                    No vision model is configured. Choose one in Settings → AI (for example <span className="font-mono text-foreground">qwen3-vl:2b</span>).
                  </span>
                  <button type="button" onClick={() => setPage("settings")} className="shrink-0 font-medium text-foreground underline underline-offset-2">
                    Open
                  </button>
                </div>
              )}

              <Button
                type="button"
                onClick={() => void ask()}
                disabled={analysisLoading || captureLoading || !screenAllowed || !visionReady}
                className="mt-2.5 h-9 w-full gap-2 rounded-xl bg-ember text-[13px] font-semibold text-[#1c1209] hover:bg-ember/90"
              >
                {analysisLoading ? <Loader2 className="size-4 animate-spin" /> : <Sparkles className="size-4" />}
                {analysisLoading ? "Looking at your screen…" : "Analyse screen"}
              </Button>

              {analysisError && (
                <div className="mt-3 flex items-start gap-2.5 rounded-xl border border-destructive/35 bg-destructive/8 px-3.5 py-3 text-[12.5px] leading-relaxed">
                  <AlertTriangle className="mt-0.5 size-4 shrink-0 text-destructive" />
                  <p className="min-w-0 flex-1 text-muted-foreground">{analysisError}</p>
                </div>
              )}

              {analysis && !analysisError && (
                <div className="mt-3 flex min-h-0 flex-1 flex-col rounded-xl border border-border/80 bg-background/40">
                  <div className="flex flex-wrap items-center gap-2 border-b border-border/70 px-3 py-2">
                    <Sparkles className="size-3.5 text-ember" />
                    <span className="label-mono text-[10px]">Analysis</span>
                    <span className="truncate font-mono text-[10px] text-muted-foreground/80">{analysis.model}</span>
                    <span className="ml-auto font-mono text-[10px] text-muted-foreground/70">{formatDuration(analysis.duration_ms)}</span>
                  </div>
                  <div className="scrollbar-thin max-h-[320px] overflow-y-auto px-3.5 py-3">
                    <Markdown content={analysis.answer} className="text-[13.5px] leading-[1.65]" />
                  </div>
                  <div className="flex flex-wrap items-center gap-2 border-t border-border/70 px-3 py-2.5">
                    <Button type="button" size="sm" onClick={continueInChat} className="h-8 gap-1.5 rounded-lg bg-secondary text-xs text-secondary-foreground hover:bg-accent">
                      <ScanEye className="size-3.5 text-ember" /> Continue in chat
                    </Button>
                    <Button type="button" size="sm" variant="outline" onClick={() => void saveAnalysisMemory()} disabled={memorySaved} className="h-8 gap-1.5 rounded-lg text-xs">
                      {memorySaved ? <Check className="size-3.5 text-success" /> : <BookmarkPlus className="size-3.5" />}
                      {memorySaved ? "Saved to memory" : "Save to memory"}
                    </Button>
                  </div>
                </div>
              )}

              {!analysis && !analysisLoading && !analysisError && (
                <div className="mt-3 rounded-xl border border-dashed border-border/80 px-3.5 py-4 text-[12px] leading-relaxed text-muted-foreground">
                  The screenshot goes to your local vision model only. Ask for guidance, error explanations, summaries or click targets. For a conversation with tools, use{" "}
                  <span className="text-foreground">Home</span> with <span className="text-foreground">Use screen</span> on.
                </div>
              )}
            </section>
          </div>

          <div className="grid gap-5 xl:grid-cols-12">
            {/* Direct controls */}
            <section className="rounded-2xl border border-border bg-card p-4 xl:col-span-7">
              <div className="mb-3.5 flex flex-wrap items-start justify-between gap-2">
                <div>
                  <p className="label-mono mb-1.5">Act immediately</p>
                  <h2 className="font-display text-[16px] font-medium tracking-[-0.01em]">Direct desktop controls</h2>
                </div>
                <p className="max-w-[300px] text-[11px] leading-relaxed text-muted-foreground">
                  These run at once because you pressed them. When the agent acts, Sollstice asks first, unless Auto-Allow in Settings → Privacy covers the routine action.
                </p>
              </div>

              <div className="grid gap-5 md:grid-cols-2">
                {/* Pointer */}
                <div>
                  <SectionLabel>Pointer · physical pixels</SectionLabel>
                  <div className="grid grid-cols-2 gap-2">
                    <div>
                      <label htmlFor="pc-x" className="mb-1 block font-mono text-[10px] text-muted-foreground">X</label>
                      <Input
                        id="pc-x"
                        type="number"
                        value={x}
                        onChange={(e) => setX(clampX(Number(e.target.value)))}
                        className="h-9 font-mono text-xs"
                      />
                    </div>
                    <div>
                      <label htmlFor="pc-y" className="mb-1 block font-mono text-[10px] text-muted-foreground">Y</label>
                      <Input
                        id="pc-y"
                        type="number"
                        value={y}
                        onChange={(e) => setY(clampY(Number(e.target.value)))}
                        className="h-9 font-mono text-xs"
                      />
                    </div>
                  </div>
                  <div className="mt-2.5 flex items-center gap-2">
                    <div className="grid grid-cols-3 gap-1">
                      <span />
                      <button type="button" aria-label="Move pointer up 40 pixels" onClick={() => setY((v) => clampY(v - 40))} className="flex size-8 items-center justify-center rounded-md border border-border bg-background/50 text-muted-foreground hover:text-foreground">
                        <ArrowUp className="size-3.5" />
                      </button>
                      <span />
                      <button type="button" aria-label="Move pointer left 40 pixels" onClick={() => setX((v) => clampX(v - 40))} className="flex size-8 items-center justify-center rounded-md border border-border bg-background/50 text-muted-foreground hover:text-foreground">
                        <ArrowLeft className="size-3.5" />
                      </button>
                      <button type="button" aria-label="Move pointer down 40 pixels" onClick={() => setY((v) => clampY(v + 40))} className="flex size-8 items-center justify-center rounded-md border border-border bg-background/50 text-muted-foreground hover:text-foreground">
                        <ArrowDown className="size-3.5" />
                      </button>
                      <button type="button" aria-label="Move pointer right 40 pixels" onClick={() => setX((v) => clampX(v + 40))} className="flex size-8 items-center justify-center rounded-md border border-border bg-background/50 text-muted-foreground hover:text-foreground">
                        <ArrowRight className="size-3.5" />
                      </button>
                    </div>
                    <div className="grid flex-1 grid-cols-2 gap-1.5">
                      <Button type="button" variant="outline" size="sm" disabled={uiBusy !== null} onClick={() => void doAction("move_mouse", { x, y })} className="h-8 text-xs">
                        <MousePointer2 className="size-3.5" /> Move
                      </Button>
                      <Button type="button" size="sm" disabled={uiBusy !== null} onClick={() => void doAction("click", { x, y, button: "left", double: false })} className="h-8 bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90">
                        <MousePointerClick className="size-3.5" /> Click
                      </Button>
                      <Button type="button" variant="outline" size="sm" disabled={uiBusy !== null} onClick={() => void doAction("click", { x, y, button: "left", double: true })} className="h-8 text-xs">
                        Double-click
                      </Button>
                      <Button type="button" variant="outline" size="sm" disabled={uiBusy !== null} onClick={() => void doAction("click", { x, y, button: "right", double: false })} className="h-8 text-xs">
                        Right-click
                      </Button>
                    </div>
                  </div>
                  <p className="mt-2 text-[11px] leading-relaxed text-muted-foreground">
                    Coordinates match the captured screenshot. {capture ? `Screen is ${capture.width}×${capture.height}.` : "Capture first to load your pointer position."}
                  </p>
                </div>

                {/* Keyboard and apps */}
                <div className="space-y-3">
                  <div>
                    <SectionLabel>Type into the focused window</SectionLabel>
                    <Textarea
                      value={typeText}
                      onChange={(e) => setTypeText(e.target.value)}
                      placeholder="Text to type…"
                      rows={2}
                      className="min-h-[60px] resize-none bg-background/50 text-[13px]"
                      aria-label="Text to type"
                    />
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={!typeText || uiBusy !== null}
                      onClick={() => {
                        void doAction("type_text", { text: typeText });
                        setTypeText("");
                      }}
                      className="mt-1.5 h-8 gap-1.5 text-xs"
                    >
                      {uiBusy === "type_text" ? <Loader2 className="size-3.5 animate-spin" /> : <Keyboard className="size-3.5" />}
                      Type text
                    </Button>
                    <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                      Click the target field first. Keystrokes go to whatever window has focus after you press the button.
                    </p>
                  </div>

                  <div>
                    <SectionLabel>Key or shortcut</SectionLabel>
                    <div className="flex gap-2">
                      <Input
                        value={keyCombo}
                        onChange={(e) => setKeyCombo(e.target.value)}
                        placeholder="CTRL+L or ENTER"
                        className="h-9 flex-1 font-mono text-xs"
                        aria-label="Key combination"
                      />
                      <Button type="button" variant="outline" size="sm" disabled={!keyCombo.trim() || uiBusy !== null} onClick={() => void doAction("press_key", { key: keyCombo.trim() })} className="h-9 gap-1.5 text-xs">
                        {uiBusy === "press_key" ? <Loader2 className="size-3.5 animate-spin" /> : <Command className="size-3.5" />}
                        Press
                      </Button>
                    </div>
                  </div>

                  <div>
                    <SectionLabel>Open an app</SectionLabel>
                    <div className="flex gap-2">
                      <Input
                        value={appName}
                        onChange={(e) => setAppName(e.target.value)}
                        placeholder="notepad, calc, mspaint, explorer, code"
                        className="h-9 flex-1 font-mono text-xs"
                        aria-label="Application name"
                      />
                      <Button type="button" variant="outline" size="sm" disabled={!appName.trim() || uiBusy !== null} onClick={() => void doAction("open_application", { name: appName.trim() })} className="h-9 gap-1.5 text-xs">
                        {uiBusy === "open_application" ? <Loader2 className="size-3.5 animate-spin" /> : <AppWindow className="size-3.5" />}
                        Open
                      </Button>
                    </div>
                    <div className="mt-1.5 flex flex-wrap gap-1">
                      {["notepad", "calc", "mspaint", "explorer"].map((app) => (
                        <button key={app} type="button" onClick={() => setAppName(app)} className="rounded border border-border px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground hover:text-foreground">
                          {app}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div>
                    <SectionLabel>Open a link</SectionLabel>
                    <div className="flex gap-2">
                      <Input
                        value={url}
                        onChange={(e) => setUrl(e.target.value)}
                        placeholder="https://example.com"
                        className="h-9 flex-1 font-mono text-xs"
                        aria-label="URL to open"
                      />
                      <Button type="button" variant="outline" size="sm" disabled={!url.trim() || uiBusy !== null} onClick={() => void doAction("open_url", { url: url.trim() })} className="h-9 gap-1.5 text-xs">
                        {uiBusy === "open_url" ? <Loader2 className="size-3.5 animate-spin" /> : <ExternalLink className="size-3.5" />}
                        Open
                      </Button>
                    </div>
                  </div>
                </div>
              </div>

              {result && (
                <div
                  className={cn(
                    "mt-4 flex items-start gap-2.5 rounded-xl border px-3.5 py-2.5 text-[12.5px] leading-relaxed",
                    result.ok ? "border-success/35 bg-success/8" : "border-destructive/35 bg-destructive/8",
                  )}
                  role="status"
                >
                  {result.ok ? <Check className="mt-0.5 size-4 shrink-0 text-success" /> : <AlertTriangle className="mt-0.5 size-4 shrink-0 text-destructive" />}
                  <div className="min-w-0 flex-1">
                    <p className="font-medium text-foreground">{result.summary}</p>
                    {!result.ok && result.output && result.output !== result.summary && (
                      <p className="mt-0.5 text-muted-foreground">{result.output}</p>
                    )}
                  </div>
                  <button type="button" onClick={() => setResult(null)} aria-label="Dismiss result" className="flex size-6 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground">
                    <X className="size-3.5" />
                  </button>
                </div>
              )}
            </section>

            {/* Recent actions */}
            <section className="flex flex-col rounded-2xl border border-border bg-card p-4 xl:col-span-5">
              <div className="mb-3.5 flex items-start justify-between gap-3">
                <div>
                  <p className="label-mono mb-1.5">Transparency</p>
                  <h2 className="font-display text-[16px] font-medium tracking-[-0.01em]">Recent desktop activity</h2>
                </div>
                <Button type="button" variant="ghost" size="icon-sm" onClick={() => void refreshActions()} aria-label="Refresh activity" className="text-muted-foreground">
                  <RefreshCw className="size-3.5" />
                </Button>
              </div>

              {actions.length === 0 ? (
                <div className="flex flex-1 flex-col items-center justify-center rounded-xl border border-dashed border-border/80 px-5 py-10 text-center">
                  <span className="mb-2.5 flex size-9 items-center justify-center rounded-xl border border-border bg-secondary text-muted-foreground">
                    <History className="size-4" />
                  </span>
                  <p className="text-[13px] font-medium text-foreground">Nothing yet</p>
                  <p className="mt-1 max-w-[250px] text-[11.5px] leading-relaxed text-muted-foreground">
                    Captures, analyses, agent actions and direct controls appear here — including actions you deny.
                  </p>
                </div>
              ) : (
                <ul className="scrollbar-thin max-h-[460px] space-y-1 overflow-y-auto pr-1">
                  {actions.map((action) => {
                    const Icon = actionIcon(action.kind);
                    return (
                      <li key={action.id} className="flex items-start gap-3 rounded-xl px-2 py-2 transition-colors hover:bg-accent/40">
                        <span
                          className={cn(
                            "mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-lg border",
                            action.approved ? "border-border bg-secondary text-ember" : "border-warning/30 bg-warning/10 text-warning",
                          )}
                        >
                          <Icon className="size-3.5" strokeWidth={1.9} />
                        </span>
                        <div className="min-w-0 flex-1">
                          <p className="text-[12.5px] leading-snug text-foreground">{action.summary}</p>
                          <p className="mt-0.5 flex flex-wrap items-center gap-x-1.5 font-mono text-[10px] text-muted-foreground/75">
                            <span>{action.source === "agent" ? "Sollstice agent" : "You"}</span>
                            <span>·</span>
                            <span>{action.source !== "agent" && action.kind === "click" && action.summary.startsWith("Denied") ? "denied" : action.kind.replace(/_/g, " ")}</span>
                            <span>·</span>
                            <span title={new Date(action.created_at).toLocaleString()}>{relativeTime(action.created_at)}</span>
                          </p>
                        </div>
                        {!action.approved && (
                          <span className="mt-0.5 shrink-0 rounded-md border border-warning/30 bg-warning/10 px-1.5 py-0.5 font-mono text-[9.5px] uppercase tracking-wide text-warning">
                            Denied
                          </span>
                        )}
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>
          </div>
        </div>
      </div>
    </div>
  );
}
