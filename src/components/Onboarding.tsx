import { useEffect, useState, type ReactNode } from "react";
import {
  AudioLines,
  BookMarked,
  Check,
  ChevronLeft,
  ChevronRight,
  Download,
  Loader2,
  Mic,
  RefreshCw,
  ScanEye,
  ShieldCheck,
  Sparkles,
  Volume2,
  WifiOff,
} from "lucide-react";
import { useStore } from "@/store";
import { call, errorMessage, on } from "@/lib/api";
import type { OllamaModel, OllamaStatus, PullDone, PullProgress, Settings } from "@/lib/types";
import { formatModelSize } from "@/lib/format";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Spotlight } from "@/components/ui/spotlight";

const STEPS = ["Welcome", "Local AI", "Privacy", "Voice"];

function Row({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <div className="flex items-start justify-between gap-6 rounded-xl border border-border/80 bg-card/60 px-4 py-3.5">
      <div className="min-w-0">
        <p className="text-[13.5px] font-medium text-foreground">{title}</p>
        {description && <p className="mt-1 text-xs leading-relaxed text-muted-foreground">{description}</p>}
      </div>
      <div className="shrink-0 pt-0.5">{children}</div>
    </div>
  );
}

export function Onboarding() {
  const settings = useStore((s) => s.settings);
  const ollama = useStore((s) => s.ollama);
  const appInfo = useStore((s) => s.appInfo);
  const voiceStatus = useStore((s) => s.voiceStatus);
  const updateSettings = useStore((s) => s.updateSettings);
  const refreshOllama = useStore((s) => s.refreshOllama);
  const refreshVoiceStatus = useStore((s) => s.refreshVoiceStatus);
  const refreshStats = useStore((s) => s.refreshStats);
  const refreshConversations = useStore((s) => s.refreshConversations);
  const pushToast = useStore((s) => s.pushToast);

  const [draft, setDraft] = useState<Settings | null>(settings);
  const [step, setStep] = useState(0);
  const [checking, setChecking] = useState(false);
  const [check, setCheck] = useState<OllamaStatus | null>(ollama);
  const [finishing, setFinishing] = useState(false);
  const [finishError, setFinishError] = useState<string | null>(null);
  const [pullName, setPullName] = useState("");
  const [pulling, setPulling] = useState(false);
  const [pullStatus, setPullStatus] = useState<string>("");
  const [pullPercent, setPullPercent] = useState<number | null>(null);
  const [pullError, setPullError] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    let offPull: (() => void) | undefined;
    let offDone: (() => void) | undefined;
    void on<PullProgress>("model:pull", (p) => {
      if (disposed) return;
      setPullStatus(p.status || "Downloading…");
      setPullPercent(p.percent ?? null);
    }).then((un) => {
      if (disposed) un();
      else offPull = un;
    });
    void on<PullDone>("model:pull_done", (p) => {
      if (disposed) return;
      setPulling(false);
      if (p.ok) {
        setPullStatus(`${p.model} is ready.`);
        setPullPercent(100);
        setPullName("");
        void runCheck(draft?.ai.ollama_url ?? "");
      } else {
        setPullError(p.error ?? "The model could not be downloaded.");
      }
    }).then((un) => {
      if (disposed) un();
      else offDone = un;
    });
    return () => {
      disposed = true;
      offPull?.();
      offDone?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft?.ai.ollama_url]);

  if (!settings || !draft) return null;

  const patchAi = (patch: Partial<Settings["ai"]>) => setDraft((d) => (d ? { ...d, ai: { ...d.ai, ...patch } } : d));
  const patchGeneral = (patch: Partial<Settings["general"]>) =>
    setDraft((d) => (d ? { ...d, general: { ...d.general, ...patch } } : d));
  const patchPrivacy = (patch: Partial<Settings["privacy"]>) =>
    setDraft((d) => (d ? { ...d, privacy: { ...d.privacy, ...patch } } : d));
  const patchVoice = (patch: Partial<Settings["voice"]>) =>
    setDraft((d) => (d ? { ...d, voice: { ...d.voice, ...patch } } : d));

  const runCheck = async (rawUrl?: string) => {
    const url = (rawUrl ?? draft.ai.ollama_url).trim();
    if (!url) return;
    setChecking(true);
    setPullError(null);
    const result = await refreshOllama(url);
    setCheck(result);
    setChecking(false);
  };

  const goNext = async () => {
    setFinishError(null);
    if (step === 0) {
      setStep(1);
      if (!check || check.url !== draft.ai.ollama_url.trim().replace(/\/+$/, "") || !check.connected) {
        await runCheck();
      }
      return;
    }
    if (step < STEPS.length - 1) setStep((s) => s + 1);
  };

  const finish = async (withoutModel = false) => {
    setFinishing(true);
    setFinishError(null);
    const finalSettings: Settings = {
      ...draft,
      ai: withoutModel ? { ...draft.ai, model: "" } : draft.ai,
      general: { ...draft.general, onboarding_complete: true },
    };
    const saved = await updateSettings(finalSettings);
    setFinishing(false);
    if (saved) {
      void refreshOllama(saved.ai.ollama_url);
      void refreshVoiceStatus();
      void refreshStats();
      void refreshConversations();
      pushToast(withoutModel ? "Setup saved. You can choose a model any time in Settings → AI." : "Sollstice is ready. Ask it anything.", "success");
    } else {
      setFinishError("Sollstice could not save your settings. Check that the app data folder is writable and try again.");
    }
  };

  const startPull = async (name: string) => {
    const model = name.trim();
    if (!model) {
      setPullError("Enter a model name, for example qwen3-vl:2b.");
      return;
    }
    setPulling(true);
    setPullError(null);
    setPullPercent(null);
    setPullStatus("Starting download…");
    try {
      await call("pull_model", { model });
    } catch (e) {
      setPulling(false);
      setPullError(errorMessage(e));
    }
  };

  const selectModel = (m: OllamaModel) => {
    const models = check?.models ?? [];
    let vision = draft.ai.vision_model;
    if (m.supports_vision && !vision) vision = m.name;
    if (!m.supports_vision && !vision) {
      const firstVision = models.find((x) => x.supports_vision);
      if (firstVision) vision = firstVision.name;
    }
    patchAi({ model: m.name, vision_model: vision });
  };

  const models = check?.models ?? [];
  const visionModels = models.filter((m) => m.supports_vision);
  const selectedModel = models.find((m) => m.name === draft.ai.model) ?? null;
  const canContinueAi = !!draft.ai.model.trim() && !!check?.connected;
  const canFinish = !finishing;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="onboarding-title"
      className="scrollbar-thin fixed inset-0 z-[90] overflow-y-auto bg-background text-foreground"
    >
      <div className="relative mx-auto flex min-h-full w-full max-w-4xl flex-col px-6 py-7 sm:px-10">
        {/* Decorative header glow (Aceternity Spotlight), kept behind content and very soft */}
        <div className="pointer-events-none absolute inset-x-0 top-0 h-[440px] overflow-hidden" aria-hidden="true">
          <Spotlight className="-top-[58%] left-[4%] h-[169%] w-[138%] opacity-100" fill="#E8925A" />
          <div className="absolute inset-0 bg-gradient-to-b from-transparent via-background/55 to-background" />
        </div>

        <div className="relative flex items-center justify-between gap-4">
          <img src="/brand/sollstice-logo-primary.svg" alt="Sollstice" className="hidden h-7 w-auto dark:block" />
          <img src="/brand/sollstice-logo-on-light.svg" alt="Sollstice" className="block h-7 w-auto dark:hidden" />
          <span className="label-mono">
            Step {step + 1} of {STEPS.length} · {STEPS[step]}
          </span>
        </div>
        <div className="relative mt-4 flex gap-1.5" aria-hidden="true">
          {STEPS.map((label, i) => (
            <span
              key={label}
              className={cn("h-[3px] flex-1 rounded-full transition-colors", i <= step ? "bg-ember" : "bg-border")}
            />
          ))}
        </div>

        <div className="relative flex-1 py-9">
          {step === 0 && (
            <div className="grid items-center gap-10 md:grid-cols-[1fr_190px]">
              <div>
                <p className="label-mono mb-4 text-ember">Local-first · Open source · No account</p>
                <h1
                  id="onboarding-title"
                  className="font-display text-[40px] font-semibold leading-[1.03] tracking-[-0.04em] sm:text-[50px]"
                >
                  Your desktop,
                  <br />
                  with a memory.
                </h1>
                <p className="mt-5 max-w-xl text-[15px] leading-relaxed text-muted-foreground">
                  Sollstice is an assistant that sits beside your work. It sees your screen when you ask, handles desktop tasks with
                  your approval, remembers what matters, and talks with you — powered by models on your own PC.
                </p>
                <div className="mt-6 max-w-sm">
                  <label htmlFor="onboarding-name" className="label-mono mb-2 block">
                    What should Sollstice call you? <span className="normal-case tracking-normal text-muted-foreground/60">(optional)</span>
                  </label>
                  <Input
                    id="onboarding-name"
                    value={draft.general.display_name}
                    onChange={(e) => patchGeneral({ display_name: e.target.value })}
                    placeholder="Your first name"
                    maxLength={40}
                    autoFocus
                    className="h-10"
                  />
                </div>
              </div>
              <div className="hidden justify-center md:flex">
                <img
                  src="/brand/sollstice-mark-tile.svg"
                  alt="Sollstice app icon"
                  className="size-[176px] rounded-[38px] border border-border/80 shadow-2xl"
                />
              </div>
            </div>
          )}

          {step === 1 && (
            <div>
              <p className="label-mono mb-3">AI engine</p>
              <h1 id="onboarding-title" className="font-display text-[32px] font-semibold tracking-[-0.03em]">
                Connect your local AI.
              </h1>
              <p className="mt-2 max-w-2xl text-sm leading-relaxed text-muted-foreground">
                Sollstice runs your questions, screenshots and tool calls through Ollama on this machine. Nothing is sent to a Sollstice
                server — there isn't one.
              </p>

              <div className="mt-6 flex flex-wrap items-end gap-2">
                <div className="min-w-[240px] flex-1">
                  <label htmlFor="onboarding-ollama" className="label-mono mb-2 block text-[10px]">
                    Ollama address
                  </label>
                  <Input
                    id="onboarding-ollama"
                    value={draft.ai.ollama_url}
                    onChange={(e) => {
                      patchAi({ ollama_url: e.target.value });
                      setCheck(null);
                    }}
                    placeholder="http://127.0.0.1:11434"
                    className="h-10 font-mono text-[12.5px]"
                    spellCheck={false}
                  />
                </div>
                <Button type="button" variant="outline" className="h-10" onClick={() => void runCheck()} disabled={checking}>
                  {checking ? <Loader2 className="size-4 animate-spin" /> : <RefreshCw className="size-4" />}
                  Check connection
                </Button>
              </div>

              <div className="mt-3 text-xs leading-relaxed">
                {checking && (
                  <span className="flex items-center gap-2 text-muted-foreground">
                    <Loader2 className="size-3.5 animate-spin" /> Looking for Ollama…
                  </span>
                )}
                {!checking && check?.connected && (
                  <span className="flex items-center gap-2 text-success">
                    <Check className="size-3.5" /> Connected to Ollama {check.version ? `v${check.version}` : ""} · {models.length}{" "}
                    {models.length === 1 ? "model" : "models"} installed
                  </span>
                )}
                {!checking && check && !check.connected && (
                  <div className="rounded-xl border border-warning/35 bg-warning/8 p-3.5 text-muted-foreground">
                    <p className="flex items-start gap-2 font-medium text-foreground">
                      <WifiOff className="mt-0.5 size-4 shrink-0 text-warning" />
                      {check.error ?? "Ollama is not reachable."}
                    </p>
                    <p className="mt-2 pl-6">
                      Install Ollama from <span className="font-mono text-foreground">ollama.com/download</span>, open it, then
                      press <span className="font-mono text-foreground">Check connection</span>. In a terminal,{" "}
                      <span className="font-mono text-foreground">ollama serve</span> starts the local service.
                    </p>
                  </div>
                )}
              </div>

              {check?.connected && (
                <div className="mt-5">
                  <p className="label-mono mb-2 text-[10px]">Choose a chat model</p>
                  {models.length === 0 ? (
                    <div className="rounded-xl border border-dashed border-border p-4 text-sm text-muted-foreground">
                      Ollama is connected, but no models are installed yet. Download one below —{" "}
                      <span className="font-mono text-foreground">qwen3-vl:2b</span> is a good small start (about 2 GB, sees
                      images, calls tools).
                    </div>
                  ) : (
                    <div className="scrollbar-thin grid max-h-[196px] gap-2 overflow-y-auto pr-1 sm:grid-cols-2">
                      {models.map((m) => {
                        const active = draft.ai.model === m.name;
                        return (
                          <button
                            key={m.name}
                            type="button"
                            onClick={() => selectModel(m)}
                            aria-pressed={active}
                            className={cn(
                              "flex items-start gap-3 rounded-xl border px-3.5 py-2.5 text-left transition-colors",
                              active
                                ? "border-ember/50 bg-ember/[0.07]"
                                : "border-border/80 bg-card/50 hover:border-border hover:bg-card",
                            )}
                          >
                            <span
                              className={cn(
                                "mt-1 flex size-4 shrink-0 items-center justify-center rounded-full border",
                                active ? "border-ember bg-ember text-[#1c1209]" : "border-input",
                              )}
                            >
                              {active && <Check className="size-2.5" strokeWidth={3} />}
                            </span>
                            <span className="min-w-0 flex-1">
                              <span className="block truncate font-mono text-[12px] text-foreground" title={m.name}>
                                {m.name}
                              </span>
                              <span className="mt-1 flex flex-wrap items-center gap-1.5 font-mono text-[9.5px] uppercase tracking-wide text-muted-foreground">
                                <span>{formatModelSize(m.size)}</span>
                                {m.supports_vision && (
                                  <span className="rounded border border-ember/30 bg-ember/10 px-1 py-px text-ember">Vision</span>
                                )}
                                {m.supports_tools && <span className="rounded border border-border px-1 py-px">Tools</span>}
                              </span>
                            </span>
                          </button>
                        );
                      })}
                    </div>
                  )}

                  {models.length > 0 && (
                    <div className="mt-4 grid gap-4 sm:grid-cols-2">
                      <div>
                        <label className="label-mono mb-2 block text-[10px]">Vision helper for screenshots</label>
                        <Select
                          value={draft.ai.vision_model && visionModels.some((m) => m.name === draft.ai.vision_model) ? draft.ai.vision_model : "auto"}
                          onValueChange={(v) => patchAi({ vision_model: v === "auto" ? "" : v })}
                        >
                          <SelectTrigger className="h-10 w-full">
                            <SelectValue placeholder="Auto" />
                          </SelectTrigger>
                          <SelectContent>
                            <SelectItem value="auto">Auto — use the chat model if it can see</SelectItem>
                            {visionModels.map((m) => (
                              <SelectItem key={m.name} value={m.name}>
                                {m.name}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      </div>
                      <div className="flex items-end">
                        <p className="text-[11.5px] leading-relaxed text-muted-foreground">
                          {selectedModel?.supports_vision
                            ? "This model can see screenshots directly."
                            : visionModels.length > 0
                              ? "This chat model is text-only. Sollstice will ask the vision helper to describe screenshots first."
                              : "This chat model is text-only and no vision model is installed. Pull qwen3-vl:2b to use Use screen."}
                        </p>
                      </div>
                    </div>
                  )}
                </div>
              )}

              <div className="mt-5 rounded-xl border border-border/80 bg-card/60 p-4">
                <p className="label-mono mb-2.5 text-[10px]">Download a model from Ollama</p>
                <div className="flex flex-wrap gap-2">
                  <Input
                    value={pullName}
                    onChange={(e) => setPullName(e.target.value)}
                    placeholder="qwen3-vl:2b"
                    disabled={!check?.connected || pulling}
                    className="h-9 min-w-[200px] flex-1 font-mono text-[12px]"
                    aria-label="Model to download"
                  />
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="h-9"
                    disabled={!check?.connected || pulling || !pullName.trim()}
                    onClick={() => void startPull(pullName)}
                  >
                    {pulling ? <Loader2 className="size-3.5 animate-spin" /> : <Download className="size-3.5" />}
                    {pulling ? "Downloading…" : "Download"}
                  </Button>
                </div>
                <div className="mt-2 flex flex-wrap items-center gap-2">
                  <span className="text-[11px] text-muted-foreground">Quick picks:</span>
                  {["qwen3-vl:2b", "qwen3:8b", "llama3.2:3b"].map((name) => (
                    <button
                      key={name}
                      type="button"
                      disabled={!check?.connected || pulling}
                      onClick={() => {
                        setPullName(name);
                        void startPull(name);
                      }}
                      className="rounded-md border border-border px-2 py-0.5 font-mono text-[10.5px] text-muted-foreground transition-colors hover:border-ember/40 hover:text-foreground disabled:opacity-50"
                    >
                      {name}
                    </button>
                  ))}
                  {!check?.connected && <span className="text-[11px] text-muted-foreground/70">Connect to Ollama to download models.</span>}
                </div>
                {(pulling || pullStatus) && !pullError && (
                  <div className="mt-3">
                    <div className="h-1.5 overflow-hidden rounded-full bg-secondary">
                      <div
                        className={cn("h-full rounded-full bg-ember transition-[width] duration-300", pullPercent === null && "w-1/3 animate-sollstice-pulse")}
                        style={pullPercent !== null ? { width: `${Math.min(100, Math.max(0, pullPercent))}%` } : undefined}
                      />
                    </div>
                    <p className="mt-1.5 font-mono text-[10.5px] text-muted-foreground">
                      {pullStatus}
                      {pullPercent !== null && !pullStatus.includes("ready") ? ` · ${pullPercent.toFixed(0)}%` : ""}
                    </p>
                  </div>
                )}
                {pullError && <p className="mt-2 text-xs leading-relaxed text-destructive">{pullError}</p>}
              </div>
            </div>
          )}

          {step === 2 && (
            <div>
              <p className="label-mono mb-3">Privacy & permissions</p>
              <h1 id="onboarding-title" className="font-display text-[32px] font-semibold tracking-[-0.03em]">
                You stay in control.
              </h1>
              <p className="mt-2 max-w-2xl text-sm leading-relaxed text-muted-foreground">
                Sollstice has no account, no analytics and no cloud of its own. Chats, memories and settings stay in a local SQLite
                database. Screenshots are taken only when you ask, and consequential actions pause for your approval.
              </p>
              <div className="mt-6 space-y-2.5">
                <Row title="Allow screen capture" description="Sollstice may capture your primary display, but only when you click Capture or send with Use screen on.">
                  <Switch checked={draft.privacy.allow_screen_capture} onCheckedChange={(v) => patchPrivacy({ allow_screen_capture: v })} aria-label="Allow screen capture" />
                </Row>
                <Row title="Leave Sollstice out of the screenshot" description="If Sollstice is in front, it is left out of the screenshot so the app behind it is in the picture. On current Windows versions it stays on screen while this happens.">
                  <Switch checked={draft.privacy.hide_window_on_capture} onCheckedChange={(v) => patchPrivacy({ hide_window_on_capture: v })} aria-label="Leave Sollstice out of the screenshot" />
                </Row>
                <Row title="Ask before clicks, typing and app launches" description="Every agent click, keystroke, key press, app launch and link opens shows you the exact action first.">
                  <Switch
                    checked={draft.privacy.confirm_clicks && draft.privacy.confirm_typing && draft.privacy.confirm_launch}
                    onCheckedChange={(v) => patchPrivacy({ confirm_clicks: v, confirm_typing: v, confirm_launch: v })}
                    aria-label="Confirm desktop actions"
                  />
                </Row>
                <Row title="Ask before reading or changing files" description="File tools stay inside your home folder and never touch credentials or browser profiles.">
                  <Switch checked={draft.privacy.confirm_files} onCheckedChange={(v) => patchPrivacy({ confirm_files: v })} aria-label="Confirm file access" />
                </Row>
                <Row
                  title="Save screenshots in chat history"
                  description="Off by default. When off, screenshot pixels are discarded after the reply; only a small “Screen attached” marker stays in the chat."
                >
                  <Switch checked={draft.privacy.save_screenshots} onCheckedChange={(v) => patchPrivacy({ save_screenshots: v })} aria-label="Save screenshots in chat history" />
                </Row>
              </div>
              <p className="mt-4 flex items-start gap-2 rounded-xl border border-border/70 bg-card/40 px-3.5 py-3 text-[11.5px] leading-relaxed text-muted-foreground">
                <ShieldCheck className="mt-0.5 size-3.5 shrink-0 text-success" />
                Your data folder on this PC: <span className="break-all font-mono text-foreground">{appInfo?.data_dir ?? "app data folder"}</span>
              </p>
            </div>
          )}

          {step === 3 && (
            <div>
              <p className="label-mono mb-3">Voice</p>
              <h1 id="onboarding-title" className="font-display text-[32px] font-semibold tracking-[-0.03em]">
                Talk to Sollstice. Hear it answer.
              </h1>
              <p className="mt-2 max-w-2xl text-sm leading-relaxed text-muted-foreground">
                Local speech uses Local Whisper for speech to text and the voices built into Windows for text to speech, so it works
                offline. Local Whisper needs a one-time engine and model download in Voice settings; you can use an
                OpenAI-compatible endpoint instead.
              </p>

              <div className="mt-5 grid gap-2.5 sm:grid-cols-3">
                <div className="rounded-xl border border-border/80 bg-card/60 p-3.5">
                  <Mic className="size-4 text-ember" />
                  <p className="mt-2 text-[13px] font-medium">Speech to text</p>
                  <p className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
                    {draft.voice.stt_provider === "openai"
                      ? "OpenAI-compatible endpoint · set up in Voice settings"
                      : voiceStatus?.local_stt_available
                        ? "Local Whisper ready"
                        : "Local Whisper needs setup in Voice settings"}
                  </p>
                </div>
                <div className="rounded-xl border border-border/80 bg-card/60 p-3.5">
                  <Volume2 className="size-4 text-ember" />
                  <p className="mt-2 text-[13px] font-medium">Text to speech</p>
                  <p className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
                    {voiceStatus?.local_tts_available
                      ? `${voiceStatus.voices.length} Windows ${voiceStatus.voices.length === 1 ? "voice" : "voices"} found`
                      : "Needs Windows voices"}
                  </p>
                </div>
                <div className="rounded-xl border border-border/80 bg-card/60 p-3.5">
                  <AudioLines className="size-4 text-ember" />
                  <p className="mt-2 text-[13px] font-medium">Voice shortcuts &amp; island</p>
                  <p className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
                    Hold <span className="font-mono text-foreground">Ctrl + Alt</span> to talk anywhere · tap{" "}
                    <span className="font-mono text-foreground">Ctrl + Win</span> for continuous conversation. The floating island shows live
                    transcription and replies.
                  </p>
                </div>
              </div>

              <div className="mt-5 space-y-2.5">
                <Row title="Speak replies out loud" description="Sollstice reads each answer aloud after it finishes. You can stop it at any time.">
                  <Switch checked={draft.voice.auto_speak} onCheckedChange={(v) => patchVoice({ auto_speak: v })} aria-label="Speak replies out loud" />
                </Row>
                <Row
                  title="Listen for a wake word"
                  description="Optional. Sollstice listens in short passes with the chosen microphone and opens the chat when it hears the phrase. It pauses while it is replying."
                >
                  <Switch
                    checked={draft.voice.wake_word_enabled}
                    onCheckedChange={(v) => patchVoice({ wake_word_enabled: v })}
                    aria-label="Enable wake word"
                  />
                </Row>
                {draft.voice.wake_word_enabled && (
                  <div className="rounded-xl border border-border/80 bg-card/60 px-4 py-3.5">
                    <label htmlFor="onboarding-wake" className="label-mono mb-2 block text-[10px]">
                      Wake phrase
                    </label>
                    <Input
                      id="onboarding-wake"
                      value={draft.voice.wake_word}
                      onChange={(e) => patchVoice({ wake_word: e.target.value })}
                      placeholder="hey sollstice"
                      maxLength={40}
                      className="h-9 max-w-xs"
                    />
                    <p className="mt-2 text-[11px] leading-relaxed text-muted-foreground">
                      Start and stop wake listening from the Voice page. It uses Local Whisper or your OpenAI-compatible endpoint
                      and the microphone chosen in Voice settings. The phrase is checked after each listening pass, not by a
                      dedicated low-power keyword chip.
                    </p>
                  </div>
                )}
                <Row title="Use an OpenAI-compatible speech provider instead" description="Optional and off by default. Audio would leave this PC. You can add a key later in Voice settings.">
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-border px-2.5 py-1 text-[11px] text-muted-foreground">
                    <Sparkles className="size-3" /> Local for now
                  </span>
                </Row>
              </div>
            </div>
          )}
        </div>

        {finishError && (
          <p className="relative mb-3 rounded-xl border border-destructive/35 bg-destructive/8 px-3.5 py-2.5 text-xs text-foreground">
            {finishError}
          </p>
        )}

        <div className="relative flex flex-wrap items-center justify-between gap-3 border-t border-border/70 pt-5">
          <div>
            {step === 1 && (
              <button
                type="button"
                onClick={() => void finish(true)}
                disabled={finishing}
                className="text-xs text-muted-foreground underline-offset-4 transition-colors hover:text-foreground hover:underline disabled:opacity-50"
              >
                Finish setup without a model for now
              </button>
            )}
          </div>
          <div className="flex items-center gap-2">
            {step > 0 && (
              <Button type="button" variant="ghost" onClick={() => setStep((s) => Math.max(0, s - 1))} disabled={finishing}>
                <ChevronLeft className="size-4" /> Back
              </Button>
            )}
            {step < STEPS.length - 1 ? (
              <Button
                type="button"
                onClick={() => void goNext()}
                disabled={step === 1 && (!canContinueAi || checking)}
                className="min-w-[118px] bg-ember font-semibold text-[#1c1209] hover:bg-ember/90"
              >
                {checking && step === 0 ? <Loader2 className="size-4 animate-spin" /> : null}
                Continue
                <ChevronRight className="size-4" />
              </Button>
            ) : (
              <Button
                type="button"
                onClick={() => void finish(false)}
                disabled={!canFinish}
                className="min-w-[150px] bg-ember font-semibold text-[#1c1209] hover:bg-ember/90"
              >
                {finishing ? <Loader2 className="size-4 animate-spin" /> : <Check className="size-4" />}
                Finish setup
              </Button>
            )}
          </div>
        </div>

        <div className="relative mt-4 flex flex-wrap items-center justify-center gap-x-5 gap-y-1 text-[10.5px] text-muted-foreground/70">
          <span className="inline-flex items-center gap-1.5">
            <ScanEye className="size-3" /> Sees only when asked
          </span>
          <span className="inline-flex items-center gap-1.5">
            <ShieldCheck className="size-3" /> Asks before acting
          </span>
          <span className="inline-flex items-center gap-1.5">
            <BookMarked className="size-3" /> Remembers on this PC
          </span>
        </div>
      </div>
    </div>
  );
}
