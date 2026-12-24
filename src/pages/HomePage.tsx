import { useEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import {
  AlertTriangle,
  ArrowUpRight,
  Check,
  ChevronDown,
  Cloud,
  GraduationCap,
  ImagePlus,
  Loader2,
  MousePointerClick,
  Paperclip,
  Pause,
  PenLine,
  Play,
  RefreshCw,
  ScanEye,
  Send,
  ShieldCheck,
  Square,
  Volume2,
  VolumeX,
  Wrench,
  X,
} from "lucide-react";
import { useStore } from "@/store";
import type { Message, TaskPlanView } from "@/lib/types";
import { greeting, prettyShortcut } from "@/lib/format";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { BlurFade } from "@/components/ui/blur-fade";
import { ShimmerButton } from "@/components/ui/shimmer-button";
import SpotlightCard from "@/components/SpotlightCard";
import { Markdown } from "@/components/Markdown";
import { ToolCard } from "@/components/ToolCard";

const SUGGESTIONS = [
  {
    title: "Look at my screen",
    description: "Capture what is in front of you, explain it, and point out what matters.",
    prompt: "Look at my screen and tell me what you see. Point out anything I should pay attention to.",
    tag: "Screen + vision",
    icon: ScanEye,
    screen: true,
    tools: true,
  },
  {
    title: "Do a desktop task",
    description: "Open Notepad and type a short list. Sollstice asks before each click and keystroke.",
    prompt:
      "Open Notepad and type a short to-do list: Buy coffee, Send the report, Call Alex. Then tell me when it is done.",
    tag: "Tools + approval",
    icon: MousePointerClick,
    screen: false,
    tools: true,
  },
  {
    title: "Draft something clear",
    description: "Turn rough thoughts into a short status update your team can read in ten seconds.",
    prompt: "Help me write a short, clear status update for my team about what I worked on today. Ask me two questions first if you need details.",
    tag: "Writing",
    icon: PenLine,
    screen: false,
    tools: false,
  },
  {
    title: "Explain a concept",
    description: "Get a plain-language explanation with one concrete example.",
    prompt: "Explain how SQLite full-text search works in plain language, with a small example.",
    tag: "Knowledge",
    icon: GraduationCap,
    screen: false,
    tools: false,
  },
];

function shortModelName(name: string): string {
  const last = name.split("/").pop() ?? name;
  return last.length > 26 ? `${last.slice(0, 25)}…` : last;
}

function ThinkingIndicator() {
  return (
    <div className="flex items-center gap-2 py-1.5 text-muted-foreground" role="status" aria-live="polite">
      <span className="flex gap-1">
        <span className="size-1.5 animate-sollstice-pulse rounded-full bg-ember" />
        <span className="size-1.5 animate-sollstice-pulse rounded-full bg-ember [animation-delay:180ms]" />
        <span className="size-1.5 animate-sollstice-pulse rounded-full bg-ember [animation-delay:360ms]" />
      </span>
      <span className="font-mono text-[11px] tracking-wide">Thinking…</span>
    </div>
  );
}

function TaskPlanCard({ plan }: { plan: TaskPlanView }) {
  const pct = plan.total ? Math.round(((plan.done + plan.skipped) / plan.total) * 100) : 0;
  const statusLabel =
    plan.status === "completed"
      ? "Done"
      : plan.status === "failed"
        ? "Finished with failed steps"
        : plan.status === "stopped"
          ? "Stopped"
          : "In progress";
  return (
    <div className="shrink-0 border-b border-border/70 bg-card/40 px-6 py-2.5">
      <div className="mx-auto w-full max-w-3xl">
        <div className="flex items-center justify-between gap-3">
          <p className="flex min-w-0 items-center gap-2 text-[12.5px] font-medium text-foreground">
            {plan.status === "running" ? (
              <Loader2 className="size-3.5 shrink-0 animate-spin text-ember" />
            ) : plan.status === "completed" ? (
              <Check className="size-3.5 shrink-0 text-success" />
            ) : (
              <AlertTriangle className="size-3.5 shrink-0 text-warning" />
            )}
            <span className="truncate">{plan.goal}</span>
          </p>
          <span className="shrink-0 font-mono text-[10.5px] text-muted-foreground">
            {statusLabel} · {plan.done}/{plan.total}
          </span>
        </div>
        <div className="mt-2 h-1 overflow-hidden rounded-full bg-secondary">
          <div
            className={`h-full rounded-full transition-[width] duration-300 ${plan.status === "completed" ? "bg-success" : plan.status === "failed" || plan.status === "stopped" ? "bg-destructive" : "bg-ember"}`}
            style={{ width: `${pct}%` }}
          />
        </div>
        <ol className="mt-2 flex flex-wrap gap-x-4 gap-y-1">
          {plan.steps.map((step, i) => (
            <li
              key={i}
              className={`flex items-center gap-1.5 text-[11.5px] ${
                step.status === "done"
                  ? "text-muted-foreground line-through"
                  : step.status === "failed"
                    ? "text-destructive"
                    : step.status === "in_progress"
                      ? "text-foreground"
                      : step.status === "skipped"
                        ? "text-muted-foreground/70 line-through"
                        : "text-muted-foreground"
              }`}
            >
              <span className="font-mono text-[10px] text-muted-foreground/70">{i + 1}.</span>
              {step.title}
            </li>
          ))}
        </ol>
      </div>
    </div>
  );
}

function MessageRow({ message, speaking, onStopSpeaking }: { message: Message; speaking: boolean; onStopSpeaking: () => void }) {
  if (message.role === "tool") return <ToolCard message={message} />;

  if (message.role === "user") {
    const screenshot = !!message.meta.screenshot;
    const attachments = Number(message.meta.attachments ?? 0);
    return (
      <div className="flex animate-sollstice-rise justify-end">
        <div className="max-w-[86%] rounded-2xl rounded-br-md border border-border/60 bg-secondary px-4 py-2.5 text-[15px] leading-relaxed text-secondary-foreground">
          {(screenshot || attachments > 0) && (
            <div className="mb-2 flex flex-wrap items-center gap-1.5">
              {screenshot && (
                <span className="inline-flex items-center gap-1 rounded-md border border-border bg-card/70 px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">
                  <ScanEye className="size-3 text-ember" /> Screen attached
                </span>
              )}
              {attachments > 0 && (
                <span className="inline-flex items-center gap-1 rounded-md border border-border bg-card/70 px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">
                  <ImagePlus className="size-3 text-ember" /> {attachments} {attachments === 1 ? "image" : "images"}
                </span>
              )}
            </div>
          )}
          <p className="whitespace-pre-wrap break-words">{message.content}</p>
        </div>
      </div>
    );
  }

  if (message.role === "assistant") {
    if (!message.content && !message.streaming) return null;
    return (
      <div className="flex animate-sollstice-rise gap-3.5">
        <img
          src="/brand/sollstice-mark.svg"
          alt=""
          aria-hidden="true"
          className="mt-0.5 hidden size-7 shrink-0 rounded-lg border border-border bg-card object-contain p-1.5 dark:block"
        />
        <img
          src="/brand/sollstice-mark-on-light.svg"
          alt=""
          aria-hidden="true"
          className="mt-0.5 hidden size-7 shrink-0 rounded-lg border border-border bg-card object-contain p-1.5 dark:hidden"
          onError={(e) => {
            (e.currentTarget as HTMLImageElement).src = "/brand/sollstice-mark.svg";
          }}
        />
        <div className="min-w-0 flex-1 pt-0.5">
          {message.content ? (
            <>
              <Markdown content={message.content} />
              {message.streaming && <span className="mt-1 inline-block h-4 w-[2px] animate-sollstice-blink bg-ember align-middle" aria-hidden="true" />}
            </>
          ) : message.streaming ? (
            <ThinkingIndicator />
          ) : null}
          {speaking && (
            <button
              type="button"
              onClick={onStopSpeaking}
              className="mt-2 inline-flex items-center gap-1.5 rounded-full border border-ember/30 bg-ember/10 px-2.5 py-1 text-[11px] font-medium text-ember transition-colors hover:bg-ember/20"
            >
              <VolumeX className="size-3" /> Stop speaking
            </button>
          )}
        </div>
      </div>
    );
  }

  return null;
}

export function HomePage() {
  const settings = useStore((s) => s.settings);
  const ollama = useStore((s) => s.ollama);
  const loadingOllama = useStore((s) => s.loadingOllama);
  const conversations = useStore((s) => s.conversations);
  const activeId = useStore((s) => s.activeConversationId);
  const messages = useStore((s) => s.messages);
  const messagesLoading = useStore((s) => s.messagesLoading);
  const sending = useStore((s) => s.sending);
  const stream = useStore((s) => s.stream);
  const chatError = useStore((s) => s.chatError);
  const notices = useStore((s) => s.notices);
  const draft = useStore((s) => s.draft);
  const useScreen = useStore((s) => s.composerUseScreen);
  const useTools = useStore((s) => s.composerUseTools);
  const pendingImages = useStore((s) => s.pendingImages);
  const speaking = useStore((s) => s.speaking);
  const speakingMessageId = useStore((s) => s.speakingMessageId);
  const stats = useStore((s) => s.stats);
  const desktopContext = useStore((s) => s.desktopContext);
  const refreshDesktopContext = useStore((s) => s.refreshDesktopContext);
  const taskPlan = useStore((s) => s.taskPlan);
  const observeOn = useStore((s) => s.observeOn);
  const observeActive = useStore((s) => s.observeActive);
  const observationPaused = useStore((s) => s.observationPaused);
  const observationBusy = useStore((s) => s.observationBusy);
  const toggleObservationPause = useStore((s) => s.toggleObservationPause);

  const setPage = useStore((s) => s.setPage);
  const setDraft = useStore((s) => s.setDraft);
  const setUseScreen = useStore((s) => s.setComposerUseScreen);
  const setUseTools = useStore((s) => s.setComposerUseTools);
  const addPendingImages = useStore((s) => s.addPendingImages);
  const removePendingImage = useStore((s) => s.removePendingImage);
  const sendMessage = useStore((s) => s.sendMessage);
  const cancelRun = useStore((s) => s.cancelRun);
  const dismissChatError = useStore((s) => s.dismissChatError);
  const pushToast = useStore((s) => s.pushToast);
  const refreshOllama = useStore((s) => s.refreshOllama);
  const updateSettings = useStore((s) => s.updateSettings);
  const stopSpeaking = useStore((s) => s.stopSpeaking);

  const [atBottom, setAtBottom] = useState(true);
  const scrollRef = useRef<HTMLDivElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const activeConversation = useMemo(
    () => conversations.find((c) => c.id === activeId) ?? null,
    [conversations, activeId],
  );
  const name = settings?.general.display_name?.trim() ?? "";
  const isCloud = settings?.ai.provider === "openai";
  const model = (isCloud ? settings?.ai.cloud_model : settings?.ai.model)?.trim() ?? "";
  const modelInfo = useMemo(
    () => (isCloud ? null : (ollama?.models.find((m) => m.name === model) ?? null)),
    [isCloud, ollama, model],
  );
  const toolsSupported = modelInfo ? modelInfo.supports_tools : true;
  const planHere = taskPlan && activeId && taskPlan.conversationId === activeId ? taskPlan : null;
  const screenAllowed = settings?.privacy.allow_screen_capture ?? true;
  const remoteOllama = !!settings && !/^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(?::\d+)?/i.test(settings.ai.ollama_url);
  const activeNotices = notices.filter((n) => n.conversationId === activeId);
  const streamInThisChat = !!stream && stream.conversationId === activeId;
  const anyStreaming = !!stream;
  const errorHere = chatError && chatError.conversationId === activeId ? chatError.text : null;
  const screenUsable = screenAllowed && !isCloud;
  const screenOn = useScreen && screenUsable;
  const missingModel = isCloud ? !settings?.ai.cloud_model?.trim() : !settings?.ai.model;
  const localOffline = !isCloud && !!model && !!ollama && !ollama.connected;
  const canSend = !sending && !anyStreaming && (draft.trim().length > 0 || pendingImages.length > 0 || screenOn);

  // Desktop context is fetched on demand only: when the page opens with context
  // awareness on, and when the window regains focus. There is no polling.
  useEffect(() => {
    if (!settings?.ai.context_enabled) return;
    void refreshDesktopContext();
    const onFocus = () => void refreshDesktopContext();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [settings?.ai.context_enabled, refreshDesktopContext]);

  // Auto-grow the composer.
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 184)}px`;
  }, [draft]);

  // Focus the composer when the page or conversation changes.
  useEffect(() => {
    const t = window.setTimeout(() => textareaRef.current?.focus(), 40);
    return () => window.clearTimeout(t);
  }, [activeId]);

  // Keep the transcript pinned to the bottom while replying, unless the user scrolled up.
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !atBottom) return;
    // The welcome screen is taller than the transcript area on small windows; keep it at the top.
    el.scrollTop = activeId ? el.scrollHeight : 0;
  }, [messages, stream?.phase, atBottom, activeId]);

  const onScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    setAtBottom(el.scrollHeight - el.scrollTop - el.clientHeight < 140);
  };

  const scrollToBottom = () => {
    setAtBottom(true);
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  };

  const doSend = async (opts?: { text?: string; useScreen?: boolean; useTools?: boolean }) => {
    setAtBottom(true);
    const ok = await sendMessage(opts);
    if (ok) {
      requestAnimationFrame(() => textareaRef.current?.focus());
    }
  };

  const onComposerKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      if (canSend) void doSend();
    }
  };

  const toggleUseScreen = () => {
    if (isCloud) {
      pushToast("Screenshots and images are only analysed locally. Switch the AI provider to Local Ollama in Settings → AI engine to use the screen.", "info");
      setPage("settings");
      return;
    }
    if (!screenAllowed) {
      pushToast("Screen access is turned off. Enable it in Settings → Privacy first.", "info");
      setPage("settings");
      return;
    }
    setUseScreen(!useScreen);
  };

  const toggleUseTools = () => {
    if (!settings?.ai.tool_calling) {
      pushToast("Tool calling is disabled in Settings → AI.", "info");
      return;
    }
    if (!toolsSupported) {
      pushToast("This model does not support tool calling. Pick a tools-capable model in Settings → AI.", "info");
      return;
    }
    setUseTools(!useTools);
  };

  const pickModel = async (next: string) => {
    if (!settings || next === settings.ai.model) return;
    const saved = await updateSettings({ ...settings, ai: { ...settings.ai, model: next } });
    if (saved) pushToast(`Now chatting with ${shortModelName(next)}.`, "success");
  };

  const phaseLabel: Record<string, string> = {
    thinking: "Thinking",
    streaming: "Writing",
    tool: "Using a tool",
    waiting_approval: "Waiting for your approval",
  };

  const hasMessages = messages.length > 0;

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* Chat header */}
      {activeId && (
        <div className="flex h-[58px] shrink-0 items-center justify-between gap-4 border-b border-border/70 px-6">
          <div className="min-w-0">
            <h1 className="truncate font-display text-[15px] font-medium tracking-[-0.01em] text-foreground">
              {activeConversation?.title ?? "Conversation"}
            </h1>
            <p className="mt-0.5 flex items-center gap-1.5 font-mono text-[10px] text-muted-foreground">
              <span>{messages.filter((m) => m.role !== "tool").length} messages</span>
              <span className="text-border">/</span>
              <span className="truncate">{model ? shortModelName(model) : isCloud ? "no cloud model" : "no model"}</span>
              <span className="text-border">/</span>
              <span className={isCloud ? "text-warning" : undefined}>{isCloud ? "cloud provider (internet)" : "on this PC"}</span>
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {settings?.ai.context_enabled && desktopContext && (
              <button
                type="button"
                onClick={() => void refreshDesktopContext()}
                title={`${
                  isCloud
                    ? settings?.ai.cloud_share_context
                      ? "Desktop context is shared with the cloud provider (read-only, refreshed on demand)."
                      : "Desktop context stays local and is not sent to the cloud provider (read-only, refreshed on demand)."
                    : "Local desktop context (read-only, refreshed on demand)."
                } Active window: ${
                  desktopContext.active_title || "(no title)"
                }. Open windows: ${desktopContext.open_windows.length}. Click to refresh.`}
                className="inline-flex max-w-[230px] items-center gap-1.5 rounded-full border border-border bg-card px-2.5 py-1 font-mono text-[10px] text-muted-foreground transition-colors hover:border-ember/40 hover:text-foreground"
              >
                <ScanEye className="size-3 shrink-0 text-ember" />
                <span className="truncate">
                  {desktopContext.active_app || "Desktop"}
                  {desktopContext.active_title ? ` — ${desktopContext.active_title}` : ""}
                </span>
              </button>
            )}
            {speaking && (
              <button
                type="button"
                onClick={stopSpeaking}
                className="inline-flex items-center gap-1.5 rounded-full border border-ember/30 bg-ember/10 px-2.5 py-1 text-[11px] font-medium text-ember hover:bg-ember/20"
              >
                <VolumeX className="size-3" /> Stop voice
              </button>
            )}
            {streamInThisChat && stream && (
              <span className="inline-flex items-center gap-2 rounded-full border border-border bg-card px-3 py-1 font-mono text-[10.5px] text-muted-foreground">
                <span className="size-1.5 animate-sollstice-pulse rounded-full bg-ember" />
                {phaseLabel[stream.phase] ?? "Working"}…
              </span>
            )}
          </div>
        </div>
      )}

      {/* Multi-step task plan (stored in the same state the Dynamic Island shows) */}
      {planHere && <TaskPlanCard plan={planHere} />}

      {/* Transcript */}
      <div ref={scrollRef} onScroll={onScroll} className="scrollbar-thin min-h-0 flex-1 overflow-y-auto">
        {!hasMessages && !messagesLoading ? (
          <div className="mx-auto flex min-h-full w-full max-w-3xl flex-col justify-center-safe px-6 py-8">
            <BlurFade delay={0.02} duration={0.5}>
              <div className="mb-6 flex items-center gap-3">
                <img src="/brand/sollstice-mark-tile.svg" alt="" className="size-10 rounded-[11px] shadow-sm" />
                <div>
                  <p className="label-mono">Local-first desktop assistant</p>
                  <p className="font-mono text-[10.5px] text-muted-foreground/70">Private by default · Open source</p>
                </div>
              </div>
              <h1 className="font-display text-[38px] font-semibold leading-[1.06] tracking-[-0.035em] text-foreground sm:text-[44px]">
                {greeting()}
                {name ? `, ${name}` : ""}.
                <br />
                <span className="text-muted-foreground">What should we get done?</span>
              </h1>
              <p className="mt-4 max-w-xl text-[15px] leading-relaxed text-muted-foreground">
                Ask anything, look at your screen, or hand Sollstice a desktop task. It sees and acts only when you allow it, and
                asks before anything that changes your PC.
              </p>
            </BlurFade>

            <BlurFade delay={0.14} duration={0.5} className="mt-8">
              <div className="grid gap-3 sm:grid-cols-2">
                {SUGGESTIONS.map((s) => {
                  const Icon = s.icon;
                  const disabled = sending || anyStreaming;
                  return (
                    <SpotlightCard
                      key={s.title}
                      theme="dark"
                      spotlightColor="#E8925A"
                      intensity={0.17}
                      spotlightSize={230}
                      softness={1}
                      borderGlow={0.85}
                      proximity={80}
                      smoothing={0.35}
                      flare={false}
                      className="!rounded-[14px] !p-0 !shadow-none"
                      style={
                        {
                          "--spotlight-card-surface": "var(--card)",
                          "--spotlight-card-border": "var(--border)",
                          "--spotlight-card-shadow": "none",
                          borderRadius: 14,
                        } as CSSProperties
                      }
                    >
                      <button
                        type="button"
                        disabled={disabled}
                        onClick={() => void doSend({ text: s.prompt, useScreen: s.screen, useTools: s.tools && toolsSupported })}
                        className="group flex h-full w-full flex-col items-start gap-2.5 p-4 text-left outline-none disabled:cursor-not-allowed disabled:opacity-60 focus-visible:ring-2 focus-visible:ring-ring"
                      >
                        <span className="flex size-8 items-center justify-center rounded-lg border border-border bg-secondary text-ember transition-colors group-hover:border-ember/40">
                          <Icon className="size-4" strokeWidth={1.8} />
                        </span>
                        <span className="block text-[14px] font-medium tracking-[-0.01em] text-foreground">{s.title}</span>
                        <span className="block text-[12.5px] leading-relaxed text-muted-foreground">{s.description}</span>
                        <span className="mt-1 flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-[0.07em] text-muted-foreground/75">
                          <ArrowUpRight className="size-3 text-ember" /> {s.tag}
                        </span>
                      </button>
                    </SpotlightCard>
                  );
                })}
              </div>
            </BlurFade>

            <BlurFade delay={0.24} duration={0.5} className="mt-6">
              <div className="flex flex-wrap items-center gap-x-5 gap-y-2 text-[11.5px] text-muted-foreground">
                <span className="inline-flex items-center gap-1.5">
                  <ShieldCheck className="size-3.5 text-success" /> Screens on request only
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <Check className="size-3.5 text-success" /> Approval before clicks, typing or file changes
                </span>
                <button
                  type="button"
                  onClick={() => setPage("memory")}
                  className="inline-flex items-center gap-1.5 underline-offset-4 hover:text-foreground hover:underline"
                >
                  {stats?.memories ?? 0} {(stats?.memories ?? 0) === 1 ? "memory" : "memories"} saved
                </button>
                {pendingImages.length > 0 && (
                  <span className="inline-flex items-center gap-1.5 text-ember">
                    <ImagePlus className="size-3.5" /> {pendingImages.length} {pendingImages.length === 1 ? "image" : "images"} ready to send
                  </span>
                )}
              </div>
            </BlurFade>
          </div>
        ) : (
          <div className="mx-auto w-full max-w-3xl px-6 py-7">
            {messagesLoading ? (
              <div className="flex items-center justify-center py-20 text-muted-foreground">
                <Loader2 className="mr-2 size-4 animate-spin" /> Loading conversation…
              </div>
            ) : (
              <div className="space-y-6">
                {messages.map((m) => (
                  <MessageRow
                    key={m.id}
                    message={m}
                    speaking={m.role === "assistant" && speaking && speakingMessageId === m.id}
                    onStopSpeaking={stopSpeaking}
                  />
                ))}
                {activeNotices.map((n) => (
                  <div key={n.id} className="flex items-start gap-2 rounded-lg border border-border/70 bg-card/50 px-3 py-2 text-xs text-muted-foreground">
                    <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                    <span>{n.text}</span>
                  </div>
                ))}
                {errorHere && (
                  <div className="flex items-start gap-2.5 rounded-xl border border-destructive/35 bg-destructive/8 px-3.5 py-3 text-[13px] leading-relaxed text-foreground">
                    <AlertTriangle className="mt-0.5 size-4 shrink-0 text-destructive" />
                    <div className="min-w-0 flex-1">
                      <p className="font-medium">Sollstice could not finish this reply</p>
                      <p className="mt-0.5 text-muted-foreground">{errorHere}</p>
                    </div>
                    <button
                      type="button"
                      onClick={dismissChatError}
                      aria-label="Dismiss error"
                      className="flex size-6 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
                    >
                      <X className="size-3.5" />
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>
        )}
      </div>

      {/* Scroll-to-bottom affordance */}
      {hasMessages && !atBottom && (
        <div className="pointer-events-none relative">
          <button
            type="button"
            onClick={scrollToBottom}
            className="pointer-events-auto absolute -top-12 left-1/2 z-10 flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-border bg-card px-3 py-1.5 text-[11px] text-muted-foreground shadow-lg transition-colors hover:text-foreground"
          >
            <ChevronDown className="size-3.5" /> Latest
          </button>
        </div>
      )}

      {/* Composer */}
      <div className="shrink-0 bg-gradient-to-t from-background via-background to-background/0 px-6 pb-4 pt-2">
        <div className="mx-auto w-full max-w-3xl">
          {(missingModel || localOffline) && (
            <div className="mb-2.5 flex flex-wrap items-center gap-2 rounded-xl border border-warning/30 bg-warning/8 px-3 py-2 text-xs text-muted-foreground">
              <AlertTriangle className="size-3.5 shrink-0 text-warning" />
              {missingModel ? (
                <span className="flex-1">
                  {isCloud
                    ? "No cloud model is set yet. Enter a cloud model in Settings → AI engine, or switch to Local Ollama."
                    : "No model is selected yet. Choose one to start chatting."}
                </span>
              ) : (
                <span className="flex-1">Ollama is offline, so Sollstice cannot reply. Start Ollama, then retry.</span>
              )}
              {missingModel ? (
                <Button size="xs" variant="outline" onClick={() => setPage("settings")} className="h-6">
                  {isCloud ? "Open AI settings" : "Choose a model"}
                </Button>
              ) : (
                <Button size="xs" variant="outline" onClick={() => void refreshOllama()} disabled={loadingOllama} className="h-6">
                  {loadingOllama ? <Loader2 className="size-3 animate-spin" /> : <RefreshCw className="size-3" />} Retry
                </Button>
              )}
            </div>
          )}

          {anyStreaming && !streamInThisChat && (
            <div className="mb-2.5 flex flex-wrap items-center gap-2 rounded-xl border border-border bg-card px-3 py-2 text-xs text-muted-foreground">
              <span className="size-1.5 animate-sollstice-pulse rounded-full bg-ember" />
              <span className="flex-1">Sollstice is still replying in another chat. You can stop that reply to send here.</span>
              <Button size="xs" variant="outline" onClick={() => void cancelRun()} className="h-6">
                <Square className="size-2.5 fill-current" /> Stop reply
              </Button>
            </div>
          )}

          <div
            className={cn(
              "rounded-2xl border border-border bg-card shadow-[0_18px_50px_-26px_rgba(0,0,0,0.65)] transition-colors focus-within:border-ember/45",
                            screenOn &&
                "border-ember/35",
            )}
          >
            {pendingImages.length > 0 && (
              <div className="flex flex-wrap gap-2 px-3.5 pt-3">
                {pendingImages.map((img) => (
                  <div key={img.id} className="group relative size-16 overflow-hidden rounded-lg border border-border bg-secondary">
                    <img src={img.dataUrl} alt={img.name} className="size-full object-cover" />
                    <button
                      type="button"
                      onClick={() => removePendingImage(img.id)}
                      aria-label={`Remove ${img.name}`}
                      className="absolute right-1 top-1 flex size-5 items-center justify-center rounded-full bg-background/90 text-foreground opacity-0 shadow transition-opacity group-hover:opacity-100 focus-visible:opacity-100"
                    >
                      <X className="size-3" />
                    </button>
                    <span className="absolute inset-x-0 bottom-0 truncate bg-background/80 px-1 py-0.5 text-[9px] text-muted-foreground">
                      {img.name}
                    </span>
                  </div>
                ))}
              </div>
            )}

            <textarea
              ref={textareaRef}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={onComposerKeyDown}
              rows={1}
              placeholder={activeId ? "Ask a follow-up, or tell Sollstice what to do…" : "Ask Sollstice anything, or describe a task…"}
              aria-label="Message Sollstice"
              className="scrollbar-thin max-h-[184px] min-h-[52px] w-full resize-none bg-transparent px-4 pt-3.5 text-[15px] leading-relaxed text-foreground outline-none placeholder:text-muted-foreground/65"
            />

            <div className="flex flex-wrap items-center gap-1.5 px-3 pb-3 pt-1">
              <Tooltip>
                <TooltipTrigger asChild>
                  <button
                    type="button"
                    onClick={toggleUseScreen}
                    aria-pressed={screenOn}
                    className={cn(
                      "inline-flex h-8 items-center gap-1.5 rounded-lg border px-2.5 text-xs font-medium transition-colors",
                      screenOn
                        ? "border-ember/40 bg-ember/12 text-ember"
                        : screenUsable
                          ? "border-transparent text-muted-foreground hover:bg-accent hover:text-foreground"
                          : "border-transparent text-muted-foreground/50",
                    )}
                  >
                    <ScanEye className="size-3.5" />
                    Use screen
                  </button>
                </TooltipTrigger>
                <TooltipContent side="top">
                  {isCloud
                    ? "Screenshots are only analysed locally. Switch the AI provider to Local Ollama to use the screen."
                    : screenAllowed
                      ? "Attach a screenshot of your primary display to this message. Captured only when you send."
                      : "Screen access is off in Settings → Privacy."}
                </TooltipContent>
              </Tooltip>

              <Tooltip>
                <TooltipTrigger asChild>
                  <button
                    type="button"
                    onClick={toggleUseTools}
                    aria-pressed={useTools}
                    className={cn(
                      "inline-flex h-8 items-center gap-1.5 rounded-lg border px-2.5 text-xs font-medium transition-colors",
                      useTools && settings?.ai.tool_calling && toolsSupported
                        ? "border-ember/40 bg-ember/12 text-ember"
                        : "border-transparent text-muted-foreground hover:bg-accent hover:text-foreground",
                    )}
                  >
                    <Wrench className="size-3.5" />
                    Tools
                  </button>
                </TooltipTrigger>
                <TooltipContent side="top">
                  {!settings?.ai.tool_calling
                    ? "Tool calling is off in Settings → AI."
                    : !toolsSupported
                      ? "This model does not support tool calling."
                      : "Let Sollstice use desktop, file and memory tools. Risky actions always ask first."}
                </TooltipContent>
              </Tooltip>

              {observeOn && (
                <Tooltip>
                  <TooltipTrigger asChild>
                    <button
                      type="button"
                      onClick={toggleObservationPause}
                      aria-pressed={observeActive}
                      aria-label={observationPaused ? "Resume screen observation" : "Pause screen observation"}
                      className={cn(
                        "inline-flex h-8 items-center gap-1.5 rounded-lg border px-2.5 text-xs font-medium transition-colors",
                        observationPaused
                          ? "border-warning/40 bg-warning/10 text-warning"
                          : "border-success/40 bg-success/10 text-success",
                      )}
                    >
                      {observationPaused ? (
                        <Play className="size-3.5" />
                      ) : observationBusy ? (
                        <Loader2 className="size-3.5 animate-spin" />
                      ) : (
                        <Pause className="size-3.5" />
                      )}
                      {observationPaused ? "Watch paused" : "Observing screen"}
                    </button>
                  </TooltipTrigger>
                  <TooltipContent side="top">
                    {observationPaused
                      ? "Screen observation is paused. Click to resume. It stops when continuous mode ends."
                      : "Sollstice is looking at the screen when it changes during continuous conversation. Click to pause."}
                  </TooltipContent>
                </Tooltip>
              )}

              <Tooltip>
                <TooltipTrigger asChild>
                  <button
                    type="button"
                    onClick={() => {
                      if (isCloud) {
                        pushToast("Images are only analysed locally. Switch the AI provider to Local Ollama to attach images.", "info");
                        return;
                      }
                      fileInputRef.current?.click();
                    }}
                    aria-label="Attach images"
                    className={cn(
                      "inline-flex size-8 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-foreground",
                      isCloud && "text-muted-foreground/50",
                    )}
                  >
                    <Paperclip className="size-3.5" />
                  </button>
                </TooltipTrigger>
                <TooltipContent side="top">
                  {isCloud ? "Images are only analysed locally. Switch to Local Ollama to attach them." : "Attach images (up to 6)"}
                </TooltipContent>
              </Tooltip>
              <input
                ref={fileInputRef}
                type="file"
                accept="image/png,image/jpeg,image/webp,image/gif"
                multiple
                className="hidden"
                onChange={(e) => {
                  const files = Array.from(e.target.files ?? []);
                  if (files.length) void addPendingImages(files);
                  e.target.value = "";
                }}
              />

              <div className="mx-1 hidden h-5 w-px bg-border sm:block" />

              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <button
                    type="button"
                    className="inline-flex h-8 min-w-0 max-w-[210px] items-center gap-1.5 rounded-lg px-2 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                    title={model || "No model selected"}
                  >
                    <span
                      className={cn(
                        "size-1.5 shrink-0 rounded-full",
                        isCloud ? (model ? "bg-warning" : "bg-destructive") : ollama?.connected ? "bg-success" : "bg-destructive",
                      )}
                    />
                    <span className="truncate font-mono text-[11px]">{model ? shortModelName(model) : isCloud ? "Choose cloud model" : "Choose model"}</span>
                    <ChevronDown className="size-3 shrink-0" />
                  </button>
                </DropdownMenuTrigger>
                <DropdownMenuContent side="top" align="start" className="scrollbar-thin max-h-80 w-72 overflow-y-auto">
                  <DropdownMenuLabel className="label-mono flex items-center justify-between gap-2 text-[10px]">
                    {isCloud ? "Cloud model (internet)" : "Chat model"}
                    {isCloud && <Cloud className="size-3 text-warning" />}
                  </DropdownMenuLabel>
                  {isCloud ? (
                    <p className="px-2 py-2 text-[11.5px] leading-relaxed text-muted-foreground">
                      {model ? (
                        <>
                          <span className="block truncate font-mono text-foreground">{model}</span>
                          <span className="mt-0.5 block">Requests leave this PC. Screenshots and images stay local.</span>
                        </>
                      ) : (
                        "No cloud model is set. Open model settings to enter one."
                      )}
                    </p>
                  ) : (
                    <>
                      {(ollama?.models.length ?? 0) === 0 && (
                        <p className="px-2 py-2 text-xs text-muted-foreground">
                          {ollama?.connected ? "No models installed in Ollama yet." : "Ollama is offline."}
                        </p>
                      )}
                      {ollama?.models.map((m) => (
                        <DropdownMenuItem key={m.name} onSelect={() => void pickModel(m.name)} className="flex items-center gap-2">
                          <span className={cn("size-1.5 shrink-0 rounded-full", m.name === model ? "bg-ember" : "bg-transparent")} />
                          <span className="min-w-0 flex-1 truncate font-mono text-[11.5px]">{m.name}</span>
                          <span className="flex shrink-0 gap-1 font-mono text-[9px] uppercase tracking-wide text-muted-foreground/80">
                            {m.supports_vision && <span className="rounded border border-border px-1">vis</span>}
                            {m.supports_tools && <span className="rounded border border-border px-1">tools</span>}
                          </span>
                        </DropdownMenuItem>
                      ))}
                    </>
                  )}
                  <DropdownMenuSeparator />
                  <DropdownMenuItem onSelect={() => setPage("settings")} className="gap-2 text-muted-foreground">
                    <Wrench className="size-3.5" /> Model settings…
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>

              <div className="ml-auto flex items-center gap-2">
                {speaking && (
                  <button
                    type="button"
                    onClick={stopSpeaking}
                    className="inline-flex h-8 items-center gap-1.5 rounded-lg px-2 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                    title="Stop speaking"
                  >
                    <Volume2 className="size-3.5 text-ember" />
                    <span className="hidden sm:inline">Speaking…</span>
                  </button>
                )}
                {anyStreaming ? (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => void cancelRun()}
                    className="h-9 rounded-[10px] border-border bg-secondary px-3 text-xs text-foreground hover:bg-accent"
                  >
                    <Square className="size-3 fill-current" />
                    Stop
                  </Button>
                ) : sending ? (
                  <Button type="button" size="sm" disabled className="h-9 rounded-[10px] px-3 text-xs">
                    <Loader2 className="size-3.5 animate-spin" />
                    {screenOn ? "Capturing…" : "Sending…"}
                  </Button>
                ) : (
                  <ShimmerButton
                    type="button"
                    disabled={!canSend}
                    onClick={() => void doSend()}
                    shimmerColor="#FFE7D1"
                    shimmerSize="0.06em"
                    shimmerDuration="2.8s"
                    borderRadius="10px"
                    background="#E8925A"
                    className="h-9 gap-1.5 border-transparent px-4 py-0 text-[13px] font-semibold text-[#1c1209] shadow-none disabled:pointer-events-none disabled:opacity-45"
                  >
                    <Send className="size-3.5" strokeWidth={2.2} />
                    Send
                  </ShimmerButton>
                )}
              </div>
            </div>
          </div>

          <div className="mt-2 flex flex-wrap items-center justify-between gap-x-4 gap-y-1 px-1 text-[10.5px] text-muted-foreground/70">
            <span>
              <kbd className="font-mono">Enter</kbd> to send · <kbd className="font-mono">Shift+Enter</kbd> for a new line
            </span>
            <span className="flex items-center gap-1.5">
              {isCloud ? (
                <>
                  <AlertTriangle className="size-3 text-warning" /> Cloud provider — prompts, memory (if shared) and tool results leave this PC
                </>
              ) : remoteOllama ? (
                <>
                  <AlertTriangle className="size-3 text-warning" /> Ollama is set to a remote address — prompts leave this PC
                </>
              ) : (
                <>
                  <ShieldCheck className="size-3 text-success/80" /> Local model · screenshots only with Use screen or screen observation
                </>
              )}
              {settings?.shortcuts?.hold_to_talk && (
                <>
                  <span className="text-border">/</span>
                  <span className="font-mono">{prettyShortcut(settings.shortcuts.hold_to_talk)}</span> hold to talk
                </>
              )}
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
