import { create } from "zustand";
import { call, emitEvent, errorMessage, isTauri, on } from "@/lib/api";
import { correctBrandWords } from "@/lib/brand";
import { plainTextForSpeech } from "@/lib/format";
import { logEvent } from "@/lib/log";
import { findBrowserOutputId, openMicrophone, WhisperCapture } from "@/lib/speech";
import type {
  ActionRecord,
  ActionResult,
  AppInfo,
  AudioInputs,
  AudioOutputs,
  ApprovalRequest,
  ApprovalResolvedEvent,
  ChatNotice,
  Conversation,
  DataStats,
  DeltaEvent,
  DesktopContext,
  DiagnosticsReport,
  DoneEvent,
  IslandActionEvent,
  IslandControlEvent,
  IslandHistoryItem,
  IslandPhase,
  IslandState,
  IslandTask,
  McpServerInput,
  Memory,
  MemoryAutoSavedEvent,
  Message,
  NoticeEvent,
  OllamaStatus,
  Page,
  PendingImage,
  PluginCommandResult,
  PluginInfo,
  PluginsStatus,
  PullDone,
  PullProgress,
  ScreenAnalysis,
  ScreenCapture,
  ScreenObservation,
  SendChatResponse,
  Settings,
  SpeechAudio,
  SttEngineStatus,
  StreamState,
  TaskPlanView,
  TaskUpdateEvent,
  ThinkingEvent,
  ToastMessage,
  ToolResultEvent,
  ToolStartEvent,
  Transcript,
  TtsBeginEvent,
  TtsChunkEvent,
  TtsDoneEvent,
  TtsFailEvent,
  TurnSavedEvent,
  TurnStartEvent,
  VoiceSettings,
  VoiceStatus,
} from "@/lib/types";

export type ListeningMode = "hold" | "continuous" | "button" | "toggle";

/** Stage of the latest spoken reply. Only `error` means something actually failed. */
export type SpeechPhase = "idle" | "generating" | "playing" | "ended" | "interrupted" | "error";
/** Where a real speech failure happened: making audio, decoding it, starting playback, the audio device, or playback itself. */
export type SpeechErrorKind = "generation" | "decoding" | "initialisation" | "device" | "playback";

// ---------------------------------------------------------------------------
// Module-level, non-reactive helpers (audio, recorder, wake loop, listeners)
// ---------------------------------------------------------------------------

let initialized = false;
let listenersReady = false;
let audio: HTMLAudioElement | null = null;
let audioUrl: string | null = null;
let mediaRecorder: MediaRecorder | null = null;
let mediaStream: MediaStream | null = null;
let mediaChunks: Blob[] = [];
let recordTimer: number | null = null;
let speechRequestId = 0;
let wakeGeneration = 0;
// Runs whose `chat:done` arrived before `send_chat` returned, so `sendMessage`
// can clear the stream instead of waiting forever.
const finishedRuns = new Set<string>();
function rememberFinishedRun(runId: string) {
  finishedRuns.add(runId);
  if (finishedRuns.size > 20) {
    const first = finishedRuns.values().next().value;
    if (first) finishedRuns.delete(first);
  }
}
// Chats deleted while a send or refresh was in flight. Bumped by Delete all
// chats; events, send responses and list refreshes from an older epoch are
// ignored so a deleted conversation cannot reappear on screen.
let chatDeleteEpoch = 0;
let pendingSendEpoch = 0;
// The send_chat command currently in flight, so Delete all chats can wait for
// the backend to register its run before cancelling every run and deleting.
let pendingSendChat: Promise<SendChatResponse> | null = null;
// Epoch of each run that finished `send_chat`; runs from an old epoch are stale.
const runEpochs = new Map<string, number>();
const staleRuns = new Set<string>();
function markStaleRun(runId: string) {
  staleRuns.add(runId);
  if (staleRuns.size > 50) {
    const first = staleRuns.values().next().value;
    if (first) staleRuns.delete(first);
  }
}
function runIsCurrent(runId: string): boolean {
  if (staleRuns.has(runId)) return false;
  const runEpoch = runEpochs.get(runId);
  if (runEpoch !== undefined) return runEpoch === chatDeleteEpoch;
  return pendingSendEpoch === chatDeleteEpoch;
}

// Capture bookkeeping. `captureKind` tells whether the active capture is the
// Local Whisper recorder or the OpenAI-compatible cloud recorder.
let captureKind: "cloud" | "whisper" | null = null;
let cloudCancelled = false;
// Last chosen-mic / chosen-output fallback that showed a toast, so repeated
// captures and utterances stay quiet.
let lastMicFallbackKey = "";
let lastOutputFallbackKey = "";
let deviceChangeBound = false;
let holdEnded = false;
// Wake-word listening captures pass by pass. These handles let Stop cancel
// the current pass immediately (Whisper VAD or cloud MediaRecorder).
let wakeCapture: WhisperCapture | null = null;
let wakeRecorder: MediaRecorder | null = null;
let wakeCloudStream: MediaStream | null = null;
let wakeAbort: (() => void) | null = null;
// Local Whisper capture (provider "local"): microphone audio, VAD, complete WAV.
let whisperCapture: WhisperCapture | null = null;
let whisperPendingFinish: "end" | "cancel" | null = null;
let continuousTimer: number | null = null;
// Automatic screen observation (continuous mode): timer and generation counter.
// The counter makes answers from a cancelled or paused check unusable.
let observationTimer: number | null = null;
let observationEpoch = 0;
// Identifies the current watching period. A new id is issued every time
// observation starts or resumes, so the backend never reuses an earlier summary.
let observationSession = 0;
let observationLive = false;

// Gemini streaming playback (Web Audio, 24 kHz mono 16-bit PCM chunks).
let geminiCtx: AudioContext | null = null;
let geminiGain: GainNode | null = null;
let geminiSources: AudioBufferSourceNode[] = [];
let geminiNextTime = 0;
let geminiSampleRate = 24000;
let geminiUtteranceId: string | null = null;
let geminiDone = false;
let geminiGotAudio = false;
let geminiPlaybackRate = 1;
let ttsWatchdog: number | null = null;

const sleep = (ms: number) => new Promise<void>((resolve) => window.setTimeout(resolve, ms));

/** Saved mic selection plus the friendly name needed to match browser inputs. */
function microphoneSelection(
  voice: VoiceSettings | undefined,
  inputs: AudioInputs | null,
): { deviceId: string; deviceName: string } {
  const deviceId = (voice?.input_device_id ?? "").trim();
  if (!deviceId) return { deviceId: "", deviceName: "" };
  const device = inputs?.devices.find((d) => d.id === deviceId);
  return { deviceId, deviceName: device?.name ?? "" };
}

function pcmBase64ToFloat32(b64: string): Float32Array<ArrayBuffer> {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) bytes[i] = bin.charCodeAt(i);
  const count = Math.floor(bytes.byteLength / 2);
  const out = new Float32Array(new ArrayBuffer(count * 4));
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  for (let i = 0; i < count; i += 1) out[i] = view.getInt16(i * 2, true) / 32768;
  return out;
}

function stopGeminiNodes() {
  const sources = geminiSources;
  geminiSources = [];
  for (const src of sources) {
    src.onended = null;
    try {
      src.stop();
    } catch {
      /* already stopped */
    }
    try {
      src.disconnect();
    } catch {
      /* ignore */
    }
  }
  try {
    geminiGain?.disconnect();
  } catch {
    /* ignore */
  }
  geminiGain = null;
  geminiUtteranceId = null;
  geminiDone = false;
  geminiGotAudio = false;
  geminiNextTime = 0;
  // Keep the shared AudioContext alive. Suspending it here raced with the
  // resume for the next utterance and could leave playback silent; output
  // routing (setSinkId) and volume are applied before every utterance instead.
}

function applyTheme(theme: Settings["general"]["theme"]) {
  const prefersDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? true;
  const dark = theme === "dark" || (theme === "system" && prefersDark);
  document.documentElement.classList.toggle("dark", dark);
  document.documentElement.style.colorScheme = dark ? "dark" : "light";
}

function stopAudioOnly() {
  if (audio) {
    // Detach the handlers BEFORE clearing the source. Setting an empty source
    // makes the media element fire an `error` event even after a normal
    // `ended`; that used to surface as a false "could not play the speech audio".
    try {
      audio.onended = null;
      audio.onerror = null;
      audio.onplaying = null;
      audio.pause();
      audio.removeAttribute("src");
      audio.load();
    } catch {
      /* ignore */
    }
  }
  audio = null;
  if (audioUrl) {
    audioUrl = null;
  }
}

function stopCloudRecorderTracks() {
  if (recordTimer !== null) {
    window.clearTimeout(recordTimer);
    recordTimer = null;
  }
  if (mediaStream) {
    mediaStream.getTracks().forEach((t) => t.stop());
    mediaStream = null;
  }
}

function blobToBase64(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = String(reader.result ?? "");
      const idx = result.indexOf(",");
      resolve(idx >= 0 ? result.slice(idx + 1) : result);
    };
    reader.onerror = () => reject(new Error("Could not read the recording."));
    reader.readAsDataURL(blob);
  });
}

// ---------------------------------------------------------------------------
// Store type
// ---------------------------------------------------------------------------

export interface AppStore {
  page: Page;
  sidebarOpen: boolean;
  paletteOpen: boolean;
  ready: boolean;
  initError: string | null;

  settings: Settings | null;
  appInfo: AppInfo | null;
  ollama: OllamaStatus | null;
  loadingOllama: boolean;
  stats: DataStats | null;

  conversations: Conversation[];
  activeConversationId: string | null;
  messages: Message[];
  messagesLoading: boolean;
  sending: boolean;
  stream: StreamState | null;
  approvals: ApprovalRequest[];
  chatError: { conversationId: string; text: string } | null;
  notices: ChatNotice[];

  draft: string;
  composerUseScreen: boolean;
  composerUseTools: boolean;
  pendingImages: PendingImage[];

  toast: ToastMessage | null;

  memories: Memory[];
  memoriesLoading: boolean;
  memoryQuery: string;
  memoryCategory: string;

  /** Plan of the current or most recent multi-step agent run. */
  taskPlan: TaskPlanView | null;
  /** Latest desktop context snapshot (on demand only, never polled). */
  desktopContext: DesktopContext | null;
  contextLoading: boolean;
  diagnostics: DiagnosticsReport | null;
  diagnosticsLoading: boolean;
  pluginsStatus: PluginsStatus | null;
  pluginsLoading: boolean;

  capture: ScreenCapture | null;
  captureLoading: boolean;
  analysis: ScreenAnalysis | null;
  analysisLoading: boolean;
  analysisError: string | null;
  actions: ActionRecord[];
  uiBusy: string | null;

  voiceStatus: VoiceStatus | null;
  audioInputs: AudioInputs | null;
  audioOutputs: AudioOutputs | null;
  voiceDraft: string;
  voiceError: string | null;
  isListening: boolean;
  listeningMode: ListeningMode | null;
  sttPartial: string;
  finalizing: boolean;
  continuous: boolean;
  /** Latest automatic screen observation (text and status only; never an image). */
  observation: ScreenObservation | null;
  observationAt: number | null;
  observationPaused: boolean;
  observationBusy: boolean;
  observationError: string | null;
  /** Screen observation is configured and allowed for this continuous session. */
  observeOn: boolean;
  /** Observation is running right now (observeOn and not paused). */
  observeActive: boolean;
  voiceCapture: { text: string; source: "hold" | "continuous" | "button" | "toggle" } | null;
  wakeActive: boolean;
  wakeLastHeard: string;
  wakeTrigger: { text: string; at: number } | null;

  speaking: boolean;
  speakingMessageId: string | null;
  speechError: string | null;
  speechState: SpeechPhase;
  speechErrorKind: SpeechErrorKind | null;

  // ---- app / navigation ----
  init: () => Promise<void>;
  setPage: (page: Page) => void;
  toggleSidebar: () => void;
  setSidebar: (open: boolean) => void;
  setPalette: (open: boolean) => void;
  pushToast: (text: string, tone?: ToastMessage["tone"]) => void;
  clearToast: () => void;

  // ---- settings / status ----
  refreshSettings: () => Promise<void>;
  refreshOllama: (url?: string) => Promise<OllamaStatus | null>;
  refreshConversations: () => Promise<void>;
  refreshStats: () => Promise<void>;
  refreshActions: () => Promise<void>;
  refreshVoiceStatus: () => Promise<void>;
  refreshAudioInputs: () => Promise<void>;
  refreshAudioOutputs: () => Promise<void>;
  updateSettings: (next: Settings) => Promise<Settings | null>;

  // ---- chat ----
  newChat: () => void;
  openConversation: (id: string) => Promise<void>;
  sendMessage: (opts?: { text?: string; useScreen?: boolean; useTools?: boolean }) => Promise<boolean>;
  cancelRun: () => Promise<void>;
  resolveApproval: (requestId: string, approved: boolean) => Promise<void>;
  deleteConversation: (id: string) => Promise<void>;
  deleteAllConversations: () => Promise<void>;
  renameConversation: (id: string, title: string) => Promise<boolean>;
  setDraft: (text: string) => void;
  setComposerUseScreen: (value: boolean) => void;
  setComposerUseTools: (value: boolean) => void;
  addPendingImages: (files: File[]) => Promise<void>;
  removePendingImage: (id: string) => void;
  clearPendingImages: () => void;
  dismissChatError: () => void;

  // ---- memory ----
  setMemoryQuery: (query: string) => void;
  setMemoryCategory: (category: string) => void;
  refreshMemories: () => Promise<void>;
  addMemory: (content: string, category: string) => Promise<boolean>;
  updateMemory: (id: string, patch: { content?: string; category?: string; pinned?: boolean }, toastOnEdit?: boolean) => Promise<boolean>;
  deleteMemory: (id: string) => Promise<void>;

  // ---- context and diagnostics ----
  refreshDesktopContext: (includeElements?: boolean) => Promise<void>;
  runDiagnostics: () => Promise<DiagnosticsReport | null>;

  // ---- plugins and MCP servers ----
  refreshPlugins: (refresh?: boolean) => Promise<PluginsStatus | null>;
  installPlugin: (path: string) => Promise<boolean>;
  installExamplePlugin: () => Promise<boolean>;
  uninstallPlugin: (id: string) => Promise<boolean>;
  setPluginEnabled: (id: string, enabled: boolean) => Promise<void>;
  setPluginPermission: (plugin: PluginInfo, permission: string, approved: boolean) => Promise<void>;
  setPluginSetting: (id: string, key: string, value: unknown) => Promise<boolean>;
  setPluginToolEnabled: (pluginId: string, tool: string, enabled: boolean) => Promise<void>;
  runPluginCommand: (id: string, commandId: string) => Promise<PluginCommandResult | null>;
  addMcpServer: (config: McpServerInput) => Promise<boolean>;
  addExampleMcpServer: () => Promise<boolean>;
  removeMcpServer: (id: string) => Promise<void>;
  setMcpEnabled: (id: string, enabled: boolean) => Promise<void>;
  updateMcpServer: (id: string, config: McpServerInput) => Promise<boolean>;
  setMcpAuth: (id: string, token: string) => Promise<boolean>;
  clearMcpAuth: (id: string) => Promise<void>;
  setMcpToolEnabled: (serverId: string, tool: string, enabled: boolean) => Promise<void>;

  // ---- computer ----
  captureScreen: () => Promise<ScreenCapture | null>;
  analyzeScreen: (question: string) => Promise<ScreenAnalysis | null>;
  runUiAction: (kind: string, args: Record<string, unknown>) => Promise<ActionResult | null>;

  // ---- voice ----
  setVoiceDraft: (text: string) => void;
  setVoiceError: (text: string | null) => void;
  clearVoiceCapture: () => void;
  sendVoiceDraft: () => Promise<void>;
  startListening: (mode: ListeningMode) => Promise<void>;
  stopListening: () => void;
  cancelCapture: () => void;
  holdStart: () => void;
  holdEnd: () => void;
  holdCancel: () => void;
  toggleMic: () => void;
  toggleContinuous: () => void;
  endContinuous: () => void;
  /** Start, stop or reschedule automatic screen observation from the current state. */
  syncObservation: () => void;
  /** Pause or resume automatic screen observation during continuous mode. */
  toggleObservationPause: () => void;
  /** Check the screen now (when observation is on and not paused). */
  observeNow: () => Promise<void>;
  interruptAll: () => void;
  stopTask: () => void;
  clearVoiceErrors: () => void;
  startWake: () => Promise<void>;
  stopWake: () => void;
  speakText: (text: string, messageId?: string) => Promise<void>;
  stopSpeaking: () => void;

  // ---- data ----
  clearAllData: () => Promise<void>;
  refreshMemoriesAfterClear: () => void;
}

// ---------------------------------------------------------------------------
// Store implementation
// ---------------------------------------------------------------------------

/** Run a plugin/MCP command that returns the full PluginsStatus. */
async function runPluginsCommand(
  command: string,
  args: Record<string, unknown> | undefined,
  set: (partial: Partial<AppStore>) => void,
  toast: (text: string, tone?: ToastMessage["tone"]) => void,
): Promise<PluginsStatus | null> {
  try {
    const status = await call<PluginsStatus>(command, args);
    set({ pluginsStatus: status, pluginsLoading: false });
    return status;
  } catch (e) {
    set({ pluginsLoading: false });
    toast(errorMessage(e), "error");
    return null;
  }
}

export const useStore = create<AppStore>((set, get) => {
  const toast = (text: string, tone: ToastMessage["tone"] = "info") => {
    const id = Date.now() + Math.random();
    set({ toast: { id, tone, text } });
    window.setTimeout(() => {
      if (get().toast?.id === id) set({ toast: null });
    }, tone === "error" ? 6500 : 4200);
  };

  const updateActiveMessages = (conversationId: string, updater: (messages: Message[]) => Message[]) => {
    if (get().activeConversationId !== conversationId) return;
    set((state) => ({ messages: updater(state.messages) }));
  };

  const upsertConversation = (conversation: Conversation) => {
    set((state) => {
      const rest = state.conversations.filter((c) => c.id !== conversation.id);
      return { conversations: [conversation, ...rest] };
    });
  };

  // ---- chat event handlers ----

  // A run starts in Rust as soon as `send_chat` is called, before the reply
  // reaches JavaScript. Events from that run can arrive while `sending` is
  // true and `stream` is still null: adopt the run instead of dropping them.
  // Finished runs are never adopted again.
  const adoptRun = (runId: string, conversationId: string): boolean => {
    const s = get();
    if (s.stream) return s.stream.runId === runId;
    if (!s.sending || finishedRuns.has(runId) || !runIsCurrent(runId)) return false;
    set({ stream: { runId, conversationId, phase: "thinking", step: 0 } });
    return true;
  };

  // Stop the current speech without reporting an error. Only a voice that was
  // actually speaking moves to `interrupted`, so the Voice page shows
  // "Playback stopped." instead of a stale phase.
  const interruptSpeech = () => {
    speechRequestId += 1;
    stopAudioOnly();
    stopGeminiNodes();
    clearTtsWatchdog();
    void call("tts_stop").catch(() => {});
    if (get().speaking) {
      set({ speaking: false, speakingMessageId: null, speechState: "interrupted", speechErrorKind: null });
    }
  };

  const handleTaskUpdate = (p: TaskUpdateEvent) => {
    if (!runIsCurrent(p.run_id)) return;
    set({
      taskPlan: {
        runId: p.run_id,
        conversationId: p.conversation_id,
        goal: p.goal,
        steps: p.steps,
        status: p.status,
        done: p.done,
        failed: p.failed,
        skipped: p.skipped,
        total: p.total,
      },
    });
  };

  const handleTurnStart = (p: TurnStartEvent) => {
    if (!adoptRun(p.run_id, p.conversation_id)) return;
    const state = get();
    if (!state.stream) return;
    set({ stream: { ...state.stream, step: p.step, phase: "thinking" } });
    updateActiveMessages(p.conversation_id, (messages) => {
      const filtered = messages.filter((m) => m.id !== p.message_id);
      return [
        ...filtered,
        {
          id: p.message_id,
          conversation_id: p.conversation_id,
          role: "assistant",
          content: "",
          images: [],
          tool_calls: [],
          tool_name: null,
          meta: { step: p.step, model: p.model },
          created_at: new Date().toISOString(),
          streaming: true,
          thinking: true,
        },
      ];
    });
  };

  const handleDelta = (p: DeltaEvent) => {
    // Only the active run may change the visible messages; a late delta from
    // a stopped or older run must never append text to the chat.
    if (!adoptRun(p.run_id, p.conversation_id)) return;
    const state = get();
    if (state.stream && (state.stream.phase === "thinking" || state.stream.phase === "streaming")) {
      set({ stream: { ...state.stream, phase: "streaming" } });
    }
    updateActiveMessages(p.conversation_id, (messages) => {
      let found = false;
      const next = messages.map((m) => {
        if (m.id !== p.message_id) return m;
        found = true;
        return { ...m, content: m.content + p.delta, thinking: false, streaming: true };
      });
      if (found) return next;
      // The delta arrived before "turn_start" was handled: create the message.
      return [
        ...next,
        {
          id: p.message_id,
          conversation_id: p.conversation_id,
          role: "assistant" as const,
          content: p.delta,
          images: [],
          tool_calls: [],
          tool_name: null,
          meta: {},
          created_at: new Date().toISOString(),
          streaming: true,
          thinking: false,
        },
      ];
    });
  };

  const handleThinking = (p: ThinkingEvent) => {
    if (!adoptRun(p.run_id, p.conversation_id)) return;
    const state = get();
    if (!state.stream) return;
    set({ stream: { ...state.stream, phase: "thinking" } });
    updateActiveMessages(p.conversation_id, (messages) =>
      messages.map((m) => (m.id === p.message_id ? { ...m, thinking: true } : m)),
    );
  };

  const handleTurnSaved = (p: TurnSavedEvent) => {
    if (!adoptRun(p.run_id, p.conversation_id)) return;
    updateActiveMessages(p.conversation_id, (messages) =>
      messages.map((m) => (m.id === p.message_id ? { ...m, streaming: false, thinking: false } : m)),
    );
  };

  const handleToolStart = (p: ToolStartEvent) => {
    if (!adoptRun(p.run_id, p.conversation_id)) return;
    set({ stream: { ...get().stream!, phase: "tool" } });
    updateActiveMessages(p.conversation_id, (messages) => {
      const id = `pending:${p.tool_call_id}`;
      const tool: Message = {
        id,
        conversation_id: p.conversation_id,
        role: "tool",
        content: "",
        images: [],
        tool_calls: [],
        tool_name: p.name,
        meta: { tool_call_id: p.tool_call_id, status: "running", arguments: p.arguments },
        created_at: new Date().toISOString(),
      };
      return [...messages.filter((m) => m.id !== id), tool];
    });
  };

  const handleToolResult = (p: ToolResultEvent) => {
    if (!adoptRun(p.run_id, p.conversation_id)) return;
    const state = get();
    if (state.stream && state.stream.phase === "tool") {
      set({ stream: { ...state.stream, phase: "thinking" } });
    }
    updateActiveMessages(p.conversation_id, (messages) => {
      const status = p.denied ? "denied" : p.ok ? "done" : "error";
      const existing = messages.find((m) => m.meta.tool_call_id === p.tool_call_id);
      const updated: Message = {
        // Older backends did not send the stored id; keep a stable key anyway.
        id: p.message_id || existing?.id || `tool:${p.tool_call_id}`,
        conversation_id: p.conversation_id,
        role: "tool",
        content: p.output,
        images: [],
        tool_calls: [],
        tool_name: p.name,
        meta: {
          ...(existing?.meta ?? {}),
          tool_call_id: p.tool_call_id,
          ok: p.ok,
          denied: p.denied,
          summary: p.summary,
          status,
        },
        created_at: existing?.created_at ?? new Date().toISOString(),
      };
      if (existing) {
        return messages.map((m) => (m.meta.tool_call_id === p.tool_call_id ? updated : m));
      }
      return [...messages, updated];
    });
  };

  const handleApproval = (p: ApprovalRequest) => {
    if (!runIsCurrent(p.run_id)) return;
    set((state) => ({
      approvals: state.approvals.some((a) => a.request_id === p.request_id) ? state.approvals : [...state.approvals, p],
      stream: state.stream && state.stream.runId === p.run_id ? { ...state.stream, phase: "waiting_approval" } : state.stream,
    }));
    // Approvals live in the main window; bring it forward so the user can decide.
    void call("show_main_window").catch(() => {});
  };

  const handleApprovalResolved = (p: ApprovalResolvedEvent) => {
    set((state) => ({
      approvals: state.approvals.filter((a) => a.request_id !== p.request_id),
      stream:
        state.stream && state.stream.phase === "waiting_approval"
          ? { ...state.stream, phase: "thinking" }
          : state.stream,
    }));
  };

  const handleNotice = (p: NoticeEvent) => {
    if (!runIsCurrent(p.run_id)) return;
    set((state) => ({
      notices: [...state.notices.slice(-5), { id: `${Date.now()}-${Math.random()}`, conversationId: p.conversation_id, text: p.text }],
    }));
  };

  const handleDone = (p: DoneEvent) => {
    const state = get();
    if (!runIsCurrent(p.run_id)) {
      // Completion from a run whose chats were deleted: never touch the
      // current state, refresh the list or speak the old reply.
      staleRuns.delete(p.run_id);
      runEpochs.delete(p.run_id);
      rememberFinishedRun(p.run_id);
      if (state.stream?.runId === p.run_id) {
        set({ stream: null, approvals: state.approvals.filter((a) => a.run_id !== p.run_id) });
      }
      return;
    }
    runEpochs.delete(p.run_id);
    let wasCurrentRun = state.stream?.runId === p.run_id;
    if (!wasCurrentRun && !state.stream && state.sending && !finishedRuns.has(p.run_id)) {
      // The run finished before `send_chat` returned. Handle it in full and
      // remember it so the later `send_chat` response does not set a stale stream.
      wasCurrentRun = true;
    }
    if (!wasCurrentRun) {
      // Late or stale completion from another run: never touch the current
      // chat, clear its streaming flags or speak an old reply. If nothing is
      // running yet, remember it so `sendMessage` does not wait forever.
      if (!state.stream) rememberFinishedRun(p.run_id);
      return;
    }
    // Remember a handled run too: its `send_chat` call may still be waiting to
    // resolve, and that response must not put a stale stream back on screen.
    rememberFinishedRun(p.run_id);
    set({
      stream: null,
      approvals: state.approvals.filter((a) => a.run_id !== p.run_id),
    });
    if (state.activeConversationId === p.conversation_id) {
      set((s) => ({
        messages: s.messages.map((m) => (m.streaming || m.thinking ? { ...m, streaming: false, thinking: false } : m)),
        chatError: p.error ? { conversationId: p.conversation_id, text: p.error } : s.chatError,
      }));
      if (p.error) toast(p.error, "error");
    }
    void get().refreshConversations();
    void get().refreshStats();
    // A finished task may have changed the screen. Refresh the automatic
    // observation soon so the next continuous turn has current context.
    if (get().observeActive) void get().observeNow();

    const current = get();
    const voice = current.settings?.voice;
    if (!p.error && !p.stopped) {
      // Auto-speak when the user asked for it, in voice-only mode, or as part
      // of a continuous conversation (when TTS is enabled).
      const shouldSpeak = !!voice && voice.tts_enabled && (voice.auto_speak || voice.voice_only_mode || current.continuous);
      const sameConversation = current.activeConversationId === p.conversation_id;
      const last = sameConversation
        ? [...current.messages].reverse().find((m) => m.role === "assistant" && m.content.trim())
        : undefined;
      if (shouldSpeak && last) {
        // Give the UI a beat to render the final text, then speak it.
        window.setTimeout(() => {
          const now = get();
          if (now.isListening || now.stream) return;
          void now.speakText(last.content, last.id).then(() => {
            const after = get();
            // Nothing was spoken (empty text after sanitising, or TTS turned
            // off in the meantime): keep a continuous conversation alive.
            if (after.continuous && !after.speaking && !after.isListening && !after.stream && !after.sending) {
              scheduleContinuousListen(320);
            }
          });
        }, 140);
      } else if (current.continuous) {
        // TTS is off (or there is nothing to speak): keep the conversation going.
        window.setTimeout(() => {
          const now = get();
          if (now.continuous && !now.isListening && !now.stream && !now.speaking) void now.startListening("continuous");
        }, 320);
      }
    } else if (p.stopped) {
      if (current.continuous) {
        window.setTimeout(() => {
          const now = get();
          if (now.continuous && !now.isListening && !now.stream) void now.startListening("continuous");
        }, 320);
      }
    } else if (p.error && current.continuous) {
      set({ continuous: false });
    }
  };

  // ---- automatic screen observation (continuous mode) ----

  const clearObservationTimer = () => {
    if (observationTimer !== null) {
      window.clearTimeout(observationTimer);
      observationTimer = null;
    }
  };

  /** Whether automatic observation is allowed for the current state (ignores pause). */
  const observationWanted = (s: AppStore): boolean => {
    if (!s.continuous || !s.settings) return false;
    const p = s.settings.privacy;
    if (!p.observe_screen_continuous || !p.allow_screen_capture) return false;
    if (s.settings.ai.provider === "openai" && !s.settings.ai.cloud_share_context) return false;
    return true;
  };

  const observationIntervalMs = (s: AppStore) =>
    Math.max(2, Math.min(60, s.settings?.privacy.observe_interval_secs ?? 5)) * 1000;

  const syncObservation = () => {
    const s = get();
    const on = observationWanted(s);
    const active = on && !s.observationPaused;
    if (s.observeOn !== on || s.observeActive !== active) set({ observeOn: on, observeActive: active });
    // A new watching period gets a new session id. When watching stops or is
    // paused, drop the in-memory frame in Rust as well as the UI state.
    if (active && !observationLive) observationSession += 1;
    if (!active && observationLive) void call("forget_observation").catch(() => {});
    observationLive = active;
    if (!on) {
      clearObservationTimer();
      observationEpoch += 1;
      const patch: Partial<AppStore> = {};
      if (s.observationPaused) patch.observationPaused = false;
      if (s.observation) patch.observation = null;
      if (s.observationAt !== null) patch.observationAt = null;
      if (s.observationBusy) patch.observationBusy = false;
      if (s.observationError !== null) patch.observationError = null;
      if (Object.keys(patch).length > 0) set(patch);
      return;
    }
    if (s.observationPaused) {
      clearObservationTimer();
      observationEpoch += 1;
      if (s.observationBusy) set({ observationBusy: false });
      return;
    }
    if (observationTimer === null && !s.observationBusy) {
      const delay = s.observation ? observationIntervalMs(s) : 250;
      observationTimer = window.setTimeout(() => {
        observationTimer = null;
        void runObservation();
      }, Math.max(120, delay));
    }
  };

  const runObservation = async () => {
    const s = get();
    if (!observationWanted(s) || s.observationPaused || s.observationBusy) return;
    const epoch = observationEpoch;
    set({ observationBusy: true });
    try {
      const obs = await call<ScreenObservation>("observe_screen", { session: observationSession });
      if (epoch !== observationEpoch) return;
      const now = Date.now();
      set((state) => {
        const prev = state.observation;
        const keep = !obs.changed && !obs.skipped && prev;
        return {
          observationBusy: false,
          observationError: null,
          observationAt: now,
          observation: {
            ...obs,
            summary: obs.summary || (keep ? prev.summary : ""),
            description: obs.description || (keep ? prev.description : ""),
            active_app: obs.active_app || (keep ? prev.active_app : ""),
            active_title: obs.active_title || (keep ? prev.active_title : ""),
          },
        };
      });
    } catch (e) {
      if (epoch !== observationEpoch) return;
      const msg = errorMessage(e);
      set({ observationBusy: false, observationError: msg });
      logEvent("warn", "observation", "Screen observation check failed", msg);
      if (/turned off/i.test(msg)) {
        // Screen access was switched off: stop until the settings change.
        clearObservationTimer();
        return;
      }
    }
    if (epoch !== observationEpoch) return;
    const after = get();
    if (observationWanted(after) && !after.observationPaused) {
      clearObservationTimer();
      observationTimer = window.setTimeout(() => {
        observationTimer = null;
        void runObservation();
      }, observationIntervalMs(after));
    }
  };

  const observeNow = async () => {
    const s = get();
    if (!observationWanted(s) || s.observationPaused || s.observationBusy) return;
    clearObservationTimer();
    await runObservation();
  };

  const toggleObservationPause = () => {
    const s = get();
    if (!s.continuous) return;
    const paused = !s.observationPaused;
    set({ observationPaused: paused });
    if (paused) {
      clearObservationTimer();
      observationEpoch += 1;
      set({ observationBusy: false, observation: null, observationAt: null });
      logEvent("info", "observation", "Screen observation paused by the user");
    } else {
      logEvent("info", "observation", "Screen observation resumed by the user");
    }
    syncObservation();
  };

  // ---- speech ----

  const clearContinuousTimer = () => {
    if (continuousTimer !== null) {
      window.clearTimeout(continuousTimer);
      continuousTimer = null;
    }
  };

  const clearTtsWatchdog = () => {
    if (ttsWatchdog !== null) {
      window.clearTimeout(ttsWatchdog);
      ttsWatchdog = null;
    }
  };

  /// Safety net for Gemini playback: Web Audio should report `onended` for the
  /// last queued buffer, but a suspended or broken output device may never do
  /// that. Finish the utterance once the scheduled audio is certainly over so
  /// the island can never stay stuck on "Speaking".
  const armTtsWatchdog = (requestId: number, ms: number) => {
    clearTtsWatchdog();
    ttsWatchdog = window.setTimeout(() => {
      ttsWatchdog = null;
      if (requestId !== speechRequestId || !get().speaking) return;
      completeSpeech(requestId, "ended");
    }, Math.max(1500, Math.min(120000, ms)));
  };

  /// Settle the active utterance exactly once. `ended` and `interrupted` are
  /// normal outcomes; only `error` sets `speechError` and shows a message, and
  /// the kind tells generation, decoding, startup and device failures apart.
  const completeSpeech = (
    requestId: number,
    outcome: "ended" | "interrupted" | "error",
    error?: string,
    kind: SpeechErrorKind = "playback",
  ) => {
    if (requestId !== speechRequestId) return;
    clearTtsWatchdog();
    stopAudioOnly();
    stopGeminiNodes();
    const state = get();
    const message = outcome === "error" ? (error ?? "Sollstice could not play the speech audio.") : null;
    set({
      speaking: false,
      speakingMessageId: null,
      speechState: outcome,
      speechErrorKind: outcome === "error" ? kind : null,
      speechError: outcome === "error" ? message : state.speechError,
    });
    if (outcome === "error" && message) {
      logEvent("warn", "tts", `Speech failed (${kind})`, message);
      toast(message, "error");
      void call("record_tts_error", { error: message }).catch(() => {});
    }
    if (outcome === "ended") void call("record_tts_success").catch(() => {});
    if (outcome === "interrupted") {
      logEvent("info", "tts", "Speech interrupted before it finished");
    }
    if (state.continuous && outcome === "ended" && !state.stream && !state.isListening && !state.sending) {
      scheduleContinuousListen(320);
    }
    if (state.continuous && outcome === "error" && !state.stream && !state.isListening) {
      scheduleContinuousListen(500);
    }
  };

  const ensureGeminiContext = (): AudioContext | null => {
    try {
      if (!geminiCtx) {
        const Ctor = window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
        if (!Ctor) return null;
        geminiCtx = new Ctor();
      }
      return geminiCtx;
    } catch {
      return null;
    }
  };

  type SinkAudioContext = AudioContext & {
    setSinkId?: (deviceId: string) => Promise<void>;
    sinkId?: string;
  };
  type SinkMediaElement = HTMLAudioElement & {
    setSinkId?: (deviceId: string) => Promise<void>;
    sinkId?: string;
  };
  type SpeechSink = { endpointId: string; deviceName: string; sinkId: string };

  const noteOutputFallback = (endpointId: string, deviceName: string, detail?: string) => {
    const key = `${endpointId}|${deviceName}`;
    logEvent(
      "warn",
      "tts",
      "Selected output device unavailable; using the Windows default output",
      detail || deviceName || endpointId,
    );
    if (lastOutputFallbackKey === key) return;
    lastOutputFallbackKey = key;
    toast(
      "The selected output device is not available. Sollstice is playing speech through the Windows default output instead.",
      "info",
    );
  };

  /// Match the saved Windows render endpoint to the browser's audio output.
  /// An empty result means the Windows default output. A missing or unopenable
  /// saved device falls back to the default without clearing the preference.
  const resolveSpeechSink = async (): Promise<SpeechSink> => {
    const s = get();
    const endpointId = (s.settings?.voice.output_device_id ?? "").trim();
    if (!endpointId) return { endpointId: "", deviceName: "", sinkId: "" };
    let outputs = s.audioOutputs;
    let device = outputs?.devices.find((d) => d.id === endpointId);
    if (!device) {
      await refreshAudioOutputs();
      outputs = get().audioOutputs;
      device = outputs?.devices.find((d) => d.id === endpointId);
    }
    if (!device) {
      noteOutputFallback(endpointId, "");
      return { endpointId, deviceName: "", sinkId: "" };
    }
    let browserId = await findBrowserOutputId(device.name);
    if (!browserId) {
      await refreshAudioOutputs();
      browserId = await findBrowserOutputId(device.name);
    }
    if (!browserId) {
      noteOutputFallback(endpointId, device.name);
      return { endpointId, deviceName: device.name, sinkId: "" };
    }
    return { endpointId, deviceName: device.name, sinkId: browserId };
  };

  const prepareGeminiOutput = async (sink: SpeechSink): Promise<void> => {
    const ctx = ensureGeminiContext() as SinkAudioContext | null;
    if (!ctx) throw new Error("Audio playback is not available in this window.");
    if (ctx.state !== "running") {
      try {
        await ctx.resume();
      } catch {
        /* reported below */
      }
    }
    if (ctx.state !== "running") {
      throw new Error(
        "Speech playback could not start because the browser blocked audio or no output device is available. Click the Sollstice window, check the selected output device, and try again.",
      );
    }
    if (typeof ctx.setSinkId === "function") {
      if ((ctx.sinkId ?? "") !== sink.sinkId) {
        try {
          await ctx.setSinkId(sink.sinkId);
        } catch (e) {
          if (sink.sinkId) {
            noteOutputFallback(sink.endpointId, sink.deviceName, errorMessage(e));
            try {
              await ctx.setSinkId("");
            } catch (e2) {
              throw new Error(`Sollstice could not start audio playback: ${errorMessage(e2)}`);
            }
          } else {
            throw new Error(`Sollstice could not start audio playback: ${errorMessage(e)}`);
          }
        }
      }
    } else if (sink.sinkId) {
      noteOutputFallback(sink.endpointId, sink.deviceName, "this browser cannot choose an output device");
    }
  };

  const handleTtsBegin = (p: TtsBeginEvent) => {
    if (p.id !== geminiUtteranceId) return;
    const ctx = ensureGeminiContext();
    if (!ctx) {
      completeSpeech(speechRequestId, "error", "Audio playback is not available in this window.", "initialisation");
      return;
    }
    if (ctx.state === "suspended") void ctx.resume().catch(() => {});
    const voice = get().settings?.voice;
    geminiSampleRate = p.sample_rate > 0 ? p.sample_rate : 24000;
    geminiPlaybackRate = Math.max(0.5, Math.min(2, voice?.speed ?? 1));
    geminiGain = ctx.createGain();
    geminiGain.gain.value = Math.max(0, Math.min(1, (voice?.volume ?? 100) / 100));
    geminiGain.connect(ctx.destination);
    geminiNextTime = ctx.currentTime + 0.05;
    geminiDone = false;
    geminiGotAudio = false;
    geminiSources = [];
    // If audio never starts (for example a suspended AudioContext), report a
    // clear failure instead of leaving the speaking state on forever.
    armTtsWatchdog(speechRequestId, 8000);
  };

  const handleTtsChunk = (p: TtsChunkEvent) => {
    if (p.id !== geminiUtteranceId) return;
    const ctx = ensureGeminiContext();
    if (!ctx) {
      completeSpeech(speechRequestId, "error", "Audio playback is not available in this window.", "initialisation");
      return;
    }
    if (!geminiGain) {
      handleTtsBegin({ id: p.id, provider: "gemini", sample_rate: geminiSampleRate, mime: "audio/l16", model: "" });
      if (!geminiGain) return;
    }
    let samples: Float32Array<ArrayBuffer>;
    try {
      samples = pcmBase64ToFloat32(p.pcm);
    } catch (e) {
      completeSpeech(
        speechRequestId,
        "error",
        `Gemini returned audio that could not be decoded: ${errorMessage(e)}`,
        "decoding",
      );
      return;
    }
    if (samples.length === 0) return;
    const requestId = speechRequestId;
    const buffer = ctx.createBuffer(1, samples.length, geminiSampleRate);
    buffer.copyToChannel(samples, 0);
    const src = ctx.createBufferSource();
    src.buffer = buffer;
    src.playbackRate.value = geminiPlaybackRate;
    src.connect(geminiGain);
    const startAt = Math.max(geminiNextTime, ctx.currentTime + 0.02);
    src.start(startAt);
    geminiNextTime = startAt + buffer.duration / geminiPlaybackRate;
    armTtsWatchdog(requestId, (geminiNextTime - ctx.currentTime) * 1000 + 2500);
    geminiGotAudio = true;
    if (get().speechState === "generating") set({ speechState: "playing" });
    geminiSources.push(src);
    src.onended = () => {
      geminiSources = geminiSources.filter((s) => s !== src);
      if (requestId === speechRequestId && geminiDone && geminiSources.length === 0) {
        completeSpeech(requestId, "ended");
      }
    };
  };

  const handleTtsDone = (p: TtsDoneEvent) => {
    if (p.id !== geminiUtteranceId) return;
    geminiDone = true;
    if (!geminiGotAudio) {
      completeSpeech(speechRequestId, "error", "Gemini returned no audio.", "generation");
      return;
    }
    if (geminiSources.length === 0) {
      completeSpeech(speechRequestId, "ended");
      return;
    }
    const ctx = geminiCtx;
    if (!ctx || ctx.state !== "running") {
      // The audio output did not run. Report the failure instead of ending
      // silently and claiming that playback finished.
      completeSpeech(
        speechRequestId,
        "error",
        "Speech playback stopped because the audio output is unavailable or was blocked. Check the selected output device and volume, then try again.",
        "device",
      );
      return;
    }
    armTtsWatchdog(speechRequestId, (geminiNextTime - ctx.currentTime) * 1000 + 2500);
  };

  const handleTtsCancelled = (p: { id?: string }) => {
    if (p.id && p.id !== geminiUtteranceId) return;
    if (get().speaking) completeSpeech(speechRequestId, "interrupted");
  };

  const handleTtsError = (p: TtsFailEvent) => {
    if (p.id !== geminiUtteranceId) return;
    const msg = p.error ?? "Gemini speech failed.";
    completeSpeech(speechRequestId, "error", msg, "generation");
  };

  const speakText = async (raw: string, messageId?: string) => {
    const voice = get().settings?.voice;
    if (!voice || !voice.tts_enabled) return;
    const text = plainTextForSpeech(raw);
    if (!text) return;
    // Supersede any current speech request.
    speechRequestId += 1;
    const requestId = speechRequestId;
    stopAudioOnly();
    stopGeminiNodes();
    clearTtsWatchdog();
    clearContinuousTimer();
    set({
      speaking: true,
      speechError: null,
      speechErrorKind: null,
      speechState: "generating",
      speakingMessageId: messageId ?? null,
    });

    // Route every provider to the chosen Windows output device before the
    // first sample is made. A missing device falls back to the Windows default
    // with a visible notice; a real playback failure is shown in the UI and
    // recorded for Diagnostics.
    let sink: SpeechSink;
    try {
      sink = await resolveSpeechSink();
    } catch (e) {
      if (requestId === speechRequestId) {
        completeSpeech(requestId, "error", `Sollstice could not prepare audio output: ${errorMessage(e)}`, "device");
      }
      return;
    }
    if (requestId !== speechRequestId) return;

    if (voice.tts_provider === "gemini") {
      try {
        await prepareGeminiOutput(sink);
      } catch (e) {
        if (requestId === speechRequestId) completeSpeech(requestId, "error", errorMessage(e), "device");
        return;
      }
      if (requestId !== speechRequestId) return;
      const id = `utt-${requestId}-${Date.now()}`;
      geminiUtteranceId = id;
      try {
        await call<string>("gemini_speak", { text, utteranceId: id });
      } catch (e) {
        if (requestId !== speechRequestId) return;
        completeSpeech(requestId, "error", errorMessage(e), "generation");
        return;
      }
      return;
    }

    let audioData: SpeechAudio;
    try {
      audioData = await call<SpeechAudio>("synthesize_speech", { text });
    } catch (e) {
      if (requestId !== speechRequestId) return;
      completeSpeech(requestId, "error", errorMessage(e), "generation");
      return;
    }
    if (requestId !== speechRequestId) return;
    audioUrl = `data:${audioData.mime};base64,${audioData.audio_base64}`;
    const el = new Audio(audioUrl);
    el.preload = "auto";
    el.volume = Math.max(0, Math.min(1, voice.volume / 100));
    if (voice.tts_provider === "openai") el.playbackRate = Math.max(0.5, Math.min(2, voice.speed || 1));
    // Settle the utterance exactly once. A real failure is only reported when
    // the audio element or `play()` actually fails; clearing the element after
    // a normal `ended` fires a spurious `error` event, which `stopAudioOnly`
    // prevents by detaching these handlers first.
    let settled = false;
    const finish = (outcome: "ended" | "interrupted" | "error", message?: string, kind?: SpeechErrorKind) => {
      if (settled) return;
      settled = true;
      if (requestId !== speechRequestId) return;
      if (audio === el) audio = null;
      completeSpeech(requestId, outcome, message, kind);
    };
    el.onplaying = () => {
      if (settled || requestId !== speechRequestId) return;
      set({ speechState: "playing" });
    };
    el.onended = () => finish("ended");
    el.onerror = () => {
      const code = el.error?.code ?? 0;
      // 1 = MEDIA_ERR_ABORTED: the load was cancelled by us, not a failure.
      if (code === 1) return;
      const detail = el.error?.message ? ` (${el.error.message})` : "";
      if (code === 3 || code === 4) {
        finish("error", `Sollstice could not decode the speech audio${detail}.`, "decoding");
      } else {
        finish("error", `Sollstice could not play the speech audio${detail}.`, "playback");
      }
    };
    audio = el;
    try {
      const sinkEl = el as SinkMediaElement;
      if (typeof sinkEl.setSinkId === "function") {
        if ((sinkEl.sinkId ?? "") !== sink.sinkId) {
          try {
            await sinkEl.setSinkId(sink.sinkId);
          } catch (e) {
            if (sink.sinkId) {
              noteOutputFallback(sink.endpointId, sink.deviceName, errorMessage(e));
              try {
                await sinkEl.setSinkId("");
              } catch (e2) {
                finish("error", `Sollstice could not play speech on the output device: ${errorMessage(e2)}`, "device");
                return;
              }
            } else {
              finish("error", `Sollstice could not play speech on the output device: ${errorMessage(e)}`, "device");
              return;
            }
          }
        }
      } else if (sink.sinkId) {
        noteOutputFallback(sink.endpointId, sink.deviceName, "this browser cannot choose an output device");
      }
      if (settled || requestId !== speechRequestId) return;
      await el.play();
      if (settled || requestId !== speechRequestId) return;
      set({ speechState: "playing" });
    } catch (e) {
      if (settled || requestId !== speechRequestId) return;
      const name = (e as { name?: string } | null)?.name ?? "";
      if (name === "AbortError") {
        // Paused, stopped or replaced by a newer utterance: not a failure.
        finish("interrupted");
      } else if (name === "NotAllowedError") {
        finish(
          "error",
          "Sollstice could not start the speech audio because this window blocked playback. Click the Sollstice window and try again.",
          "initialisation",
        );
      } else if (name === "NotSupportedError") {
        finish(
          "error",
          "Sollstice could not start audio playback. Check that an output device is connected and not muted.",
          "device",
        );
      } else {
        finish("error", `Sollstice could not start audio playback: ${errorMessage(e)}`, "initialisation");
      }
    }
  };

  /// Stop speaking at once. In continuous mode the microphone reopens so the
  /// user can talk again; stopTask/endContinuous clear `continuous` first.
  const stopSpeaking = () => {
    const wasSpeaking = get().speaking;
    speechRequestId += 1;
    stopAudioOnly();
    stopGeminiNodes();
    clearTtsWatchdog();
    void call("tts_stop").catch(() => {});
    set({ speaking: false, speakingMessageId: null, speechState: wasSpeaking ? "interrupted" : get().speechState });
    if (wasSpeaking) logEvent("info", "tts", "Speech stopped by the user");
    if (wasSpeaking && get().continuous) scheduleContinuousListen(260);
  };

  // ---- listening (hold-to-talk, continuous, mic button, wake loop) ----

  const abortRun = () => {
    const stream = get().stream;
    if (!stream) return;
    void call("cancel_chat", { runId: stream.runId }).catch(() => {});
    set((s) => ({
      stream: null,
      approvals: s.approvals.filter((a) => a.run_id !== stream.runId),
    }));
  };

  const clearVoiceErrors = () => {
    set({ voiceError: null, speechError: null, chatError: null });
  };

  const scheduleContinuousListen = (delay: number) => {
    clearContinuousTimer();
    continuousTimer = window.setTimeout(() => {
      continuousTimer = null;
      const s = get();
      if (!s.continuous || s.isListening || s.stream || s.sending || s.speaking) return;
      const v = s.settings?.voice;
      if (!v) return;
      if (!v.dictation_enabled) {
        set({ continuous: false, voiceError: "Dictation is turned off. Turn it on in Voice settings to use continuous conversation." });
        return;
      }
      void startListeningInternal("continuous");
    }, delay);
  };

  /// Turn a final transcript into action. Hold-to-talk, the mic shortcut and
  /// continuous conversation submit on their own; the Voice page button fills
  /// the editable transcript box instead.
  const finalizeTranscript = (text: string, mode: ListeningMode) => {
    captureKind = null;
    holdEnded = false;
    // Correct the assistant's name before the transcript is sent to the AI or
    // put into the dictation box ("Solstice" -> "Sollstice").
    const cleaned = correctBrandWords(text).trim();
    const continuous = get().continuous;
    if (mode === "continuous" && !continuous) {
      // Continuous conversation was switched off while this capture was still
      // finishing. Do not send the leftover transcript.
      set({ isListening: false, listeningMode: null, sttPartial: "", finalizing: false });
      return;
    }
    if (!cleaned) {
      set({ isListening: false, listeningMode: null, sttPartial: "", finalizing: false });
      if (mode === "continuous" && continuous) {
        scheduleContinuousListen(420);
        return;
      }
      const msg = "No speech was recognised. Check your microphone and try again.";
      set({ voiceError: msg });
      toast(msg, "error");
      return;
    }
    if (mode === "button") {
      set({
        isListening: false,
        listeningMode: null,
        sttPartial: "",
        finalizing: false,
        voiceDraft: cleaned,
        voiceCapture: { text: cleaned, source: "button" },
        voiceError: null,
      });
      return;
    }
    set({ isListening: false, listeningMode: null, sttPartial: "", finalizing: false, voiceError: null });
    void (async () => {
      const ok = await get().sendMessage({ text: cleaned, useTools: true });
      if (!ok) {
        const latest = get();
        const reason =
          latest.toast?.tone === "error"
            ? latest.toast.text
            : "Sollstice could not send that message. Check the selected model in Settings.";
        set({ voiceError: reason });
        if (mode === "continuous" && latest.continuous) {
          clearContinuousTimer();
          set({ continuous: false });
        }
      }
    })();
  };

  const finishListening = () => {
    const s = get();
    if (!s.isListening || !s.listeningMode) return;
    if (captureKind === "cloud") {
      holdEnded = true;
      set({ finalizing: true });
      if (mediaRecorder && mediaRecorder.state !== "inactive") {
        try {
          mediaRecorder.stop();
        } catch {
          /* ignore */
        }
      }
      return;
    }
    if (captureKind === "whisper") {
      holdEnded = true;
      set({ finalizing: true });
      if (whisperCapture) whisperCapture.finish();
      else whisperPendingFinish = "end";
      return;
    }
  };

  const cancelCapture = () => {
    const s = get();
    if (!s.isListening && !captureKind) return;
    if (captureKind === "cloud") {
      cloudCancelled = true;
      stopCloudRecorderTracks();
      if (mediaRecorder) {
        try {
          if (mediaRecorder.state !== "inactive") mediaRecorder.stop();
        } catch {
          /* ignore */
        }
        mediaRecorder = null;
      }
    } else if (captureKind === "whisper") {
      if (whisperCapture) {
        whisperCapture.cancel();
        whisperCapture = null;
      } else {
        whisperPendingFinish = "cancel";
      }
    }
    captureKind = null;
    holdEnded = false;
    set({ isListening: false, listeningMode: null, sttPartial: "", finalizing: false });
  };

  const failWhisperCapture = (mode: ListeningMode, message: string) => {
    captureKind = null;
    holdEnded = false;
    whisperPendingFinish = null;
    logEvent("error", "stt", "Speech capture failed", message);
    set({
      isListening: false,
      listeningMode: null,
      sttPartial: "",
      finalizing: false,
      voiceError: message,
      continuous: mode === "continuous" ? false : get().continuous,
    });
    toast(message, "error");
  };

  const handleWhisperNoSpeech = (mode: ListeningMode, reason: "silence" | "too_short" | "max") => {
    captureKind = null;
    holdEnded = false;
    whisperPendingFinish = null;
    logEvent("info", "stt", `No speech captured (${reason}, mode=${mode})`);
    set({ isListening: false, listeningMode: null, sttPartial: "", finalizing: false });
    if (mode === "continuous" && get().continuous) {
      scheduleContinuousListen(420);
      return;
    }
    const msg =
      reason === "too_short"
        ? "That recording was too short. Hold on a little longer and speak clearly."
        : "No speech was recognised. Speak while Sollstice is listening, then pause or release.";
    set({ voiceError: msg });
    if (mode === "toggle" || mode === "button" || mode === "hold") toast(msg, "info");
  };

  /// The VAD ended the utterance: transcribe the complete WAV and act on it.
  const finishWhisperCapture = async (
    capture: WhisperCapture,
    wav: string,
    speechMs: number,
    mode: ListeningMode,
  ) => {
    set({ finalizing: true });
    const started = performance.now();
    try {
      const tr = await call<Transcript>("transcribe_whisper", { audioBase64: wav, partial: false });
      if (whisperCapture !== capture) return;
      whisperCapture = null;
      const text = (tr.text ?? "").trim();
      logEvent(
        "info",
        "stt",
        `Whisper transcript ready (${(speechMs / 1000).toFixed(1)} s of speech, ${Math.round(performance.now() - started)} ms)`,
        text.slice(0, 240),
      );
      finalizeTranscript(text, mode);
    } catch (e) {
      if (whisperCapture !== capture) return;
      whisperCapture = null;
      failWhisperCapture(mode, errorMessage(e));
    }
  };

  /// A chosen mic could not be matched or opened for browser capture; the
  /// capture uses the Windows default instead. Log it and tell the user once
  /// per saved microphone.
  const noteMicrophoneFallback = (selection: { deviceId: string; deviceName: string }) => {
    if (!selection.deviceId) return;
    logEvent(
      "warn",
      "stt",
      "Selected microphone unavailable for browser capture; using Windows default",
      selection.deviceName || selection.deviceId,
    );
    const key = `${selection.deviceId}|${selection.deviceName}`;
    if (lastMicFallbackKey === key) return;
    lastMicFallbackKey = key;
    toast(
      "The selected microphone is not available for browser capture. Sollstice is using the Windows default microphone instead.",
      "info",
    );
  };

  /// Local Whisper capture: microphone → PCM → VAD → complete WAV → final
  /// transcription. Live previews update `sttPartial` while the speaker talks.
  const recordWhisper = async (mode: ListeningMode) => {
    captureKind = "whisper";
    whisperPendingFinish = null;
    const voice = get().settings?.voice;
    let selection = microphoneSelection(voice, get().audioInputs);
    if (selection.deviceId && !selection.deviceName) {
      // The saved mic was missing at the last refresh. Refresh once so a
      // reconnected device is used instead of falling back blindly.
      await refreshAudioInputs();
      selection = microphoneSelection(get().settings?.voice, get().audioInputs);
    }
    const silenceMs = Math.max(350, voice?.vad_silence_ms ?? 1200);
    const maxSeconds = Math.max(4, voice?.vad_max_seconds ?? 30);
    let capture: WhisperCapture | null = null;
    try {
      capture = await WhisperCapture.start(
        {
          mode: mode === "hold" || mode === "toggle" || mode === "button" ? mode : "continuous",
          silenceMs,
          maxSeconds,
          inputDeviceId: selection.deviceId,
          inputDeviceName: selection.deviceName,
          transcribePartial: async (wav) => {
            const tr = await call<Transcript>("transcribe_whisper", { audioBase64: wav, partial: true });
            return (tr.text ?? "").trim();
          },
        },
        {
          onPartial: (text) => {
            if (!capture || whisperCapture !== capture) return;
            const now = get();
            if (!now.isListening || now.listeningMode !== mode) return;
            set({ sttPartial: correctBrandWords(text) });
          },
          onFinal: (wav, speechMs) => {
            if (!capture || whisperCapture !== capture) return;
            void finishWhisperCapture(capture, wav, speechMs, mode);
          },
          onNoSpeech: (reason) => {
            if (!capture || whisperCapture !== capture) return;
            whisperCapture = null;
            handleWhisperNoSpeech(mode, reason);
          },
          onError: (message) => {
            if (!capture || whisperCapture !== capture) return;
            whisperCapture = null;
            failWhisperCapture(mode, message);
          },
          onState: (state) => {
            if (!capture || whisperCapture !== capture) return;
            if (state === "finalizing") set({ finalizing: true });
          },
          onDeviceFallback: () => noteMicrophoneFallback(selection),
        },
      );
    } catch (e) {
      // The user may have cancelled while the microphone permission prompt was
      // open (or switched mode). Do not show an error for a capture they
      // already cancelled.
      const stillWanted = captureKind === "whisper" && get().isListening && get().listeningMode === mode;
      captureKind = null;
      whisperPendingFinish = null;
      whisperCapture = null;
      if (!stillWanted) {
        set({ isListening: false, listeningMode: null, sttPartial: "", finalizing: false });
        return;
      }
      failWhisperCapture(mode, errorMessage(e));
      return;
    }
    const started = capture;
    const pending = whisperPendingFinish;
    whisperPendingFinish = null;
    const now = get();
    if (pending === "cancel" || captureKind !== "whisper" || !now.isListening || now.listeningMode !== mode) {
      started.cancel();
      return;
    }
    whisperCapture = started;
    if (pending === "end" || holdEnded) {
      holdEnded = true;
      set({ finalizing: true });
      started.finish();
    }
  };

  const recordCloud = async (mode: ListeningMode) => {
    captureKind = "cloud";
    cloudCancelled = false;
    try {
      if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === "undefined") {
        throw new Error("Microphone recording is not available in this window. Switch to Local Whisper or type your message.");
      }
      let selection = microphoneSelection(get().settings?.voice, get().audioInputs);
      if (selection.deviceId && !selection.deviceName) {
        await refreshAudioInputs();
        selection = microphoneSelection(get().settings?.voice, get().audioInputs);
      }
      const opened = await openMicrophone(
        { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
        selection,
      );
      const stream = opened.stream;
      if (cloudCancelled || !get().isListening || get().listeningMode !== mode) {
        stream.getTracks().forEach((t) => t.stop());
        return;
      }
      if (selection.deviceId && !opened.matchedSelected) noteMicrophoneFallback(selection);
      mediaStream = stream;
      mediaChunks = [];
      let recorder: MediaRecorder;
      if (MediaRecorder.isTypeSupported("audio/webm")) {
        recorder = new MediaRecorder(stream, { mimeType: "audio/webm" });
      } else if (MediaRecorder.isTypeSupported("audio/mp4")) {
        recorder = new MediaRecorder(stream, { mimeType: "audio/mp4" });
      } else {
        recorder = new MediaRecorder(stream);
      }
      mediaRecorder = recorder;
      const fail = (msg: string) => {
        captureKind = null;
        set({ isListening: false, listeningMode: null, sttPartial: "", finalizing: false, voiceError: msg });
        if (mode === "continuous") set({ continuous: false });
        toast(msg, "error");
      };
      recorder.ondataavailable = (event) => {
        if (event.data.size > 0) mediaChunks.push(event.data);
      };
      recorder.onerror = () => {
        stopCloudRecorderTracks();
        mediaRecorder = null;
        if (cloudCancelled) {
          cloudCancelled = false;
          return;
        }
        fail("The microphone recording failed.");
      };
      recorder.onstop = async () => {
        const mime = (recorder.mimeType || "audio/webm").split(";")[0];
        const blob = new Blob(mediaChunks, { type: mime });
        mediaChunks = [];
        mediaRecorder = null;
        const cancelled = cloudCancelled;
        cloudCancelled = false;
        stopCloudRecorderTracks();
        if (cancelled) return;
        if (blob.size < 600) {
          captureKind = null;
                if (mode === "continuous" && get().continuous) {
            set({ isListening: false, listeningMode: null, finalizing: false, sttPartial: "" });
            scheduleContinuousListen(380);
          } else {
            const msg = "That recording was too short. Hold on a little longer and speak clearly.";
            set({ isListening: false, listeningMode: null, finalizing: false, voiceError: msg });
            if (mode === "toggle") toast(msg, "info");
          }
          return;
        }
        try {
          const base64 = await blobToBase64(blob);
          const tr = await call<Transcript>("transcribe_audio", { audioBase64: base64, mime });
          finalizeTranscript(tr.text, mode);
        } catch (e) {
          const msg = errorMessage(e);
          captureKind = null;
                set({ isListening: false, listeningMode: null, finalizing: false, voiceError: msg });
          if (mode === "continuous") set({ continuous: false });
          toast(msg, "error");
        }
      };
      recorder.start();
      const maxMs = Math.max(4000, (get().settings?.voice.vad_max_seconds ?? 15) * 1000);
      recordTimer = window.setTimeout(() => {
        if (mediaRecorder === recorder && recorder.state !== "inactive") recorder.stop();
      }, maxMs);
    } catch (e) {
      stopCloudRecorderTracks();
      mediaRecorder = null;
      captureKind = null;
        if (cloudCancelled) {
        cloudCancelled = false;
        return;
      }
      // openMicrophone already turns permission, missing-device and busy-device
      // failures into clear, actionable messages.
      const msg = errorMessage(e);
      set({ isListening: false, listeningMode: null, finalizing: false, voiceError: msg });
      if (mode === "continuous") set({ continuous: false });
      toast(msg, "error");
    }
  };

  const startListeningInternal = async (mode: ListeningMode) => {
    const state = get();
    if (!state.settings) return;
    if (state.isListening || captureKind) return;
    const voice = state.settings.voice;
    if (!voice.dictation_enabled) {
      const msg = "Dictation is turned off. Turn it on in Voice settings to use the microphone.";
      set({ voiceError: msg, continuous: mode === "continuous" ? false : state.continuous });
      toast(msg, "error");
      return;
    }
    const stopWithError = (msg: string) => {
      set({ voiceError: msg, continuous: mode === "continuous" ? false : get().continuous });
      toast(msg, "error");
    };
    if (voice.stt_provider === "openai") {
      // Clear setup prompt when the endpoint is not ready: no recording starts.
      const base = voice.openai_base_url.trim();
      const model = voice.openai_stt_model.trim();
      let keyConfigured = false;
      try {
        keyConfigured = (await call<{ configured: boolean }>("get_openai_key_status")).configured;
      } catch {
        /* reported as not ready below */
      }
      if (!keyConfigured || !base || !model) {
        stopWithError(
          "The OpenAI-compatible speech endpoint is not set up yet. Open Voice settings → Speech to text and save its API key, base URL and model, or switch to Local Whisper.",
        );
        return;
      }
    } else {
      // Local Whisper must be installed before recording; otherwise no capture starts.
      let engine: SttEngineStatus | null = null;
      try {
        engine = await call<SttEngineStatus>("get_stt_engine_status");
      } catch {
        /* reported as not ready below */
      }
      const ready =
        !!engine &&
        engine.engine_installed &&
        engine.vad_installed &&
        !!engine.models.find((m) => m.id === voice.stt_model)?.installed;
      if (!ready) {
        stopWithError(
          "Local Whisper is not set up yet. Open Voice settings → Speech to text and download the engine and model, or choose an OpenAI-compatible endpoint.",
        );
        return;
      }
    }
    if (get().isListening || captureKind) return;
    if (state.wakeActive) get().stopWake();
    set({
      voiceError: null,
      voiceCapture: mode === "button" ? state.voiceCapture : null,
      isListening: true,
      listeningMode: mode,
      sttPartial: "",
      finalizing: false,
    });
    if (voice.stt_provider === "openai") {
      await recordCloud(mode);
      return;
    }
    await recordWhisper(mode);
  };

  const startListening = async (mode: ListeningMode) => {
    await startListeningInternal(mode);
  };

  /// VoicePage/overlay stop controls: end the capture now and transcribe what
  /// was said (button and toggle captures submit; hold submits).
  const stopListening = () => {
    if (get().isListening) finishListening();
  };

  // ---- global voice actions (shortcuts, island controls) ----

  const holdStart = () => {
    const s = get();
    if (!s.settings || !s.settings.general.onboarding_complete) return;
    if (s.isListening) {
      if (s.listeningMode === "hold") return;
      cancelCapture();
    }
    if (s.continuous) {
      clearContinuousTimer();
      set({ continuous: false });
    }
    if (s.speaking || s.stream) {
      interruptSpeech();
      abortRun();
    }
    void startListeningInternal("hold");
  };

  const holdEnd = () => {
    if (get().listeningMode === "hold" && get().isListening) finishListening();
  };

  const holdCancel = () => {
    if (get().listeningMode === "hold" && get().isListening) cancelCapture();
  };

  const endContinuous = () => {
    clearContinuousTimer();
    const s = get();
    set({ continuous: false });
    if (s.isListening && s.listeningMode === "continuous") cancelCapture();
    interruptSpeech();
    if (s.stream) abortRun();
  };

  const toggleContinuous = () => {
    const s = get();
    if (!s.settings || !s.settings.general.onboarding_complete) return;
    if (s.continuous) {
      endContinuous();
      return;
    }
    if (!s.settings.voice.dictation_enabled) {
      const msg = "Dictation is turned off. Turn it on in Voice settings to use continuous conversation.";
      set({ voiceError: msg });
      toast(msg, "error");
      return;
    }
    if (s.wakeActive) get().stopWake();
    if (s.speaking) interruptSpeech();
    if (s.isListening && s.listeningMode !== "continuous") cancelCapture();
    set({ continuous: true, voiceError: null });
    if (get().stream || get().sending) return; // a reply is in progress; listening resumes after it
    void startListeningInternal("continuous");
  };

  const interruptAll = () => {
    const s = get();
    if (!s.settings || !s.settings.general.onboarding_complete) return;
    const continuous = s.continuous;
    if (!s.speaking && !s.stream && !s.isListening) return;
    if (s.isListening) cancelCapture();
    interruptSpeech();
    abortRun();
    if (continuous) scheduleContinuousListen(380);
  };

  const stopTask = () => {
    clearContinuousTimer();
    const s = get();
    set({ continuous: false });
    if (s.isListening) cancelCapture();
    interruptSpeech();
    abortRun();
  };

  const toggleMic = () => {
    const s = get();
    if (!s.settings || !s.settings.general.onboarding_complete) return;
    if (s.isListening) {
      if (s.listeningMode === "continuous") endContinuous();
      else finishListening();
      return;
    }
    if (s.continuous) {
      if (!s.stream && !s.sending && !s.speaking) void startListeningInternal("continuous");
      return;
    }
    if (s.speaking || s.stream) {
      interruptSpeech();
      abortRun();
    }
    void startListeningInternal("toggle");
  };

  const handleWakeTrigger = (remainder: string) => {
    const state = get();
    set({ wakeTrigger: { text: remainder, at: Date.now() }, wakeLastHeard: remainder || state.wakeLastHeard });
    set({ page: "home" });
    set({ draft: remainder });
    if (remainder && state.settings?.voice.wake_auto_send) {
      void get().sendMessage({ text: remainder });
    } else {
      toast(remainder ? "Wake word heard. Your command is ready in the chat box." : "Wake word heard. What can I help with?", "success");
    }
  };

  /// One wake-word listening pass with the chosen microphone. Local Whisper
  /// records until the speaker pauses (VAD) and transcribes offline; the
  /// OpenAI-compatible endpoint sends a short 4-second clip. Both use the
  /// saved input device and fall back to the Windows default microphone.
  const wakeListenOnce = async (generation: number): Promise<string> => {
    const state = get();
    const voice = state.settings?.voice;
    if (!voice) return "";
    let selection = microphoneSelection(voice, state.audioInputs);
    if (selection.deviceId && !selection.deviceName) {
      await refreshAudioInputs();
      selection = microphoneSelection(get().settings?.voice, get().audioInputs);
    }
    if (voice.stt_provider === "openai") {
      const opened = await openMicrophone(
        { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
        selection,
      );
      if (generation !== wakeGeneration || !get().wakeActive) {
        opened.stream.getTracks().forEach((t) => t.stop());
        return "";
      }
      if (selection.deviceId && !opened.matchedSelected) noteMicrophoneFallback(selection);
      const stream = opened.stream;
      wakeCloudStream = stream;
      let timer: number | null = null;
      try {
        const mime = MediaRecorder.isTypeSupported("audio/webm")
          ? "audio/webm"
          : MediaRecorder.isTypeSupported("audio/mp4")
            ? "audio/mp4"
            : "";
        const chunks: Blob[] = [];
        const blob = await new Promise<Blob>((resolve, reject) => {
          let rec: MediaRecorder;
          try {
            rec = mime ? new MediaRecorder(stream, { mimeType: mime }) : new MediaRecorder(stream);
          } catch (e) {
            reject(new Error(errorMessage(e)));
            return;
          }
          wakeRecorder = rec;
          rec.ondataavailable = (event) => {
            if (event.data.size > 0) chunks.push(event.data);
          };
          rec.onerror = () => reject(new Error("The microphone recording failed."));
          rec.onstop = () => resolve(new Blob(chunks, { type: (rec.mimeType || "audio/webm").split(";")[0] }));
          wakeAbort = () => {
            try {
              if (rec.state !== "inactive") rec.stop();
              else resolve(new Blob([], { type: "audio/webm" }));
            } catch {
              resolve(new Blob([], { type: "audio/webm" }));
            }
          };
          rec.start();
          timer = window.setTimeout(() => {
            if (rec.state !== "inactive") rec.stop();
          }, 4000);
        });
        wakeRecorder = null;
        if (generation !== wakeGeneration || !get().wakeActive) return "";
        if (blob.size < 600) return "";
        const base64 = await blobToBase64(blob);
        if (generation !== wakeGeneration || !get().wakeActive) return "";
        const tr = await call<Transcript>("transcribe_audio", {
          audioBase64: base64,
          mime: blob.type || "audio/webm",
        });
        return (tr.text ?? "").trim();
      } finally {
        if (timer !== null) window.clearTimeout(timer);
        wakeRecorder = null;
        wakeAbort = null;
        try {
          stream.getTracks().forEach((t) => t.stop());
        } catch {
          /* ignore */
        }
        if (wakeCloudStream === stream) wakeCloudStream = null;
      }
    }

    return await new Promise<string>((resolve, reject) => {
      let settled = false;
      let capture: WhisperCapture | null = null;
      const settle = (fn: () => void) => {
        if (settled) return;
        settled = true;
        wakeCapture = null;
        wakeAbort = null;
        fn();
      };
      wakeAbort = () => settle(() => resolve(""));
      void WhisperCapture.start(
        {
          mode: "continuous",
          silenceMs: Math.min(1100, Math.max(450, voice.vad_silence_ms ?? 800)),
          maxSeconds: Math.min(7, Math.max(3, voice.vad_max_seconds ?? 5)),
          transcribePartial: async () => "",
          inputDeviceId: selection.deviceId,
          inputDeviceName: selection.deviceName,
        },
        {
          onPartial: () => {},
          onFinal: (wav) => {
            void (async () => {
              try {
                const tr = await call<Transcript>("transcribe_whisper", { audioBase64: wav, partial: false });
                settle(() => resolve((tr.text ?? "").trim()));
              } catch (e) {
                settle(() => reject(new Error(errorMessage(e))));
              }
            })();
          },
          onNoSpeech: () => settle(() => resolve("")),
          onError: (message) => settle(() => reject(new Error(message))),
          onDeviceFallback: () => noteMicrophoneFallback(selection),
        },
      )
        .then((started) => {
          capture = started;
          if (settled || generation !== wakeGeneration || !get().wakeActive) {
            started.cancel();
            settle(() => resolve(""));
            return;
          }
          wakeCapture = started;
        })
        .catch((e) => settle(() => reject(new Error(errorMessage(e)))));
      // Keeps the closure reference for TypeScript and allows Stop to cancel
      // the active pass immediately.
      void capture;
    });
  };

  const runWakeLoop = async (generation: number, wakeWord: string) => {
    const wakeNorm = wakeWord.toLowerCase().replace(/[.,!?;:]/g, " ").replace(/\s+/g, " ").trim();
    while (generation === wakeGeneration && get().wakeActive) {
      // Do not listen to ourselves while replying, speaking or capturing.
      if (get().stream || get().isListening || get().speaking) {
        await sleep(350);
        continue;
      }
      let text = "";
      try {
        text = correctBrandWords(await wakeListenOnce(generation)).trim();
      } catch (e) {
        const msg = errorMessage(e);
        if (!/no speech/i.test(msg)) {
          if (generation === wakeGeneration) {
            set({ wakeActive: false, voiceError: msg });
            toast(msg, "error");
          }
          break;
        }
      }
      if (generation !== wakeGeneration || !get().wakeActive) break;
      if (text) {
        set({ wakeLastHeard: text });
        const norm = text.toLowerCase().replace(/[.,!?;:]/g, " ").replace(/\s+/g, " ").trim();
        const at = wakeNorm ? norm.indexOf(wakeNorm) : -1;
        if (at >= 0) {
          const remainder = norm.slice(at + wakeNorm.length).replace(/^[\s,.:;!?-]+/, "").trim();
          handleWakeTrigger(remainder);
          await sleep(400);
        }
      }
      await sleep(120);
    }
  };

  const startWake = async () => {
    const state = get();
    if (state.wakeActive || !state.settings) return;
    const voice = state.settings.voice;
    const stopWithError = (msg: string) => {
      set({ voiceError: msg });
      toast(msg, "error");
    };
    if (voice.stt_provider === "openai") {
      const base = voice.openai_base_url.trim();
      const model = voice.openai_stt_model.trim();
      let keyConfigured = false;
      try {
        keyConfigured = (await call<{ configured: boolean }>("get_openai_key_status")).configured;
      } catch {
        /* reported below */
      }
      if (!keyConfigured || !base || !model) {
        stopWithError(
          "Wake-word listening needs the OpenAI-compatible speech endpoint. Open Voice settings → Speech to text and save its API key, base URL and model, or switch to Local Whisper.",
        );
        return;
      }
    } else {
      let engine: SttEngineStatus | null = null;
      try {
        engine = await call<SttEngineStatus>("get_stt_engine_status");
      } catch {
        /* reported below */
      }
      const ready =
        !!engine &&
        engine.engine_installed &&
        engine.vad_installed &&
        !!engine.models.find((m) => m.id === voice.stt_model)?.installed;
      if (!ready) {
        stopWithError(
          "Wake-word listening needs Local Whisper. Open Voice settings → Speech to text and download the engine and model, or choose an OpenAI-compatible endpoint.",
        );
        return;
      }
    }
    if (get().wakeActive || get().isListening) return;
    wakeGeneration += 1;
    const generation = wakeGeneration;
    set({ wakeActive: true, wakeLastHeard: "", wakeTrigger: null, voiceError: null });
    void runWakeLoop(generation, get().settings?.voice.wake_word || "hey sollstice");
  };

  const stopWake = () => {
    wakeGeneration += 1;
    const abort = wakeAbort;
    wakeAbort = null;
    if (wakeCapture) {
      wakeCapture.cancel();
      wakeCapture = null;
    }
    if (wakeRecorder) {
      try {
        if (wakeRecorder.state !== "inactive") wakeRecorder.stop();
      } catch {
        /* ignore */
      }
      wakeRecorder = null;
    }
    if (wakeCloudStream) {
      try {
        wakeCloudStream.getTracks().forEach((t) => t.stop());
      } catch {
        /* ignore */
      }
      wakeCloudStream = null;
    }
    abort?.();
    set({ wakeActive: false });
  };

  // ---- event wiring ----

  const attachListeners = async () => {
    if (listenersReady) return;
    listenersReady = true;
    await on<TurnStartEvent>("chat:turn_start", handleTurnStart);
    await on<DeltaEvent>("chat:delta", handleDelta);
    await on<ThinkingEvent>("chat:thinking", handleThinking);
    await on<TurnSavedEvent>("chat:turn_saved", handleTurnSaved);
    await on<ToolStartEvent>("chat:tool_start", handleToolStart);
    await on<ToolResultEvent>("chat:tool_result", handleToolResult);
    await on<ApprovalRequest>("chat:approval", handleApproval);
    await on<ApprovalResolvedEvent>("chat:approval_resolved", handleApprovalResolved);
    await on<NoticeEvent>("chat:notice", handleNotice);
    await on<DoneEvent>("chat:done", handleDone);
    await on<TaskUpdateEvent>("task:update", handleTaskUpdate);
    await on<MemoryAutoSavedEvent>("memory:auto_saved", (p) => {
      const count = p.memories.length;
      if (count > 0) {
        const first = p.memories[0]?.content ?? "";
        toast(
          `Saved ${count} ${count === 1 ? "memory" : "memories"} automatically: “${first.length > 70 ? `${first.slice(0, 67)}…` : first}”`,
          "success",
        );
      }
      void get().refreshMemories();
    });
    await on<ActionRecord>("computer:action", (record) => {
      set((state) => ({ actions: [record, ...state.actions.filter((a) => a.id !== record.id)].slice(0, 80) }));
    });
    await on<TtsBeginEvent>("tts:begin", handleTtsBegin);
    await on<TtsChunkEvent>("tts:chunk", handleTtsChunk);
    await on<TtsDoneEvent>("tts:done", handleTtsDone);
    await on<TtsFailEvent>("tts:error", handleTtsError);
    await on<{ id?: string }>("tts:cancelled", handleTtsCancelled);
    await on<IslandControlEvent>("island:control", (p) => {
      switch (p.action) {
        case "hold-start":
          holdStart();
          break;
        case "hold-end":
          holdEnd();
          break;
        case "hold-cancel":
          holdCancel();
          break;
        case "continuous-toggle":
          toggleContinuous();
          break;
        case "interrupt":
          interruptAll();
          break;
        case "toggle-mic":
          toggleMic();
          break;
        case "stop-task":
          stopTask();
          break;
        case "open-island":
        case "open-history": {
          // The island window expands itself. If the island is switched off,
          // bring the main window forward instead.
          const settings = get().settings;
          if (settings && !settings.overlay.enabled) void call("show_main_window").catch(() => {});
          break;
        }
      }
    });
    await on<IslandActionEvent>("island:action", (p) => {
      switch (p.action) {
        case "microphone":
          toggleMic();
          break;
        case "continuous-toggle":
          toggleContinuous();
          break;
        case "interrupt":
          interruptAll();
          break;
        case "stop-task":
          stopTask();
          break;
        case "dismiss-error":
          clearVoiceErrors();
          break;
        case "observation-toggle":
          toggleObservationPause();
          break;
        case "open-main":
          void call("show_main_window").catch(() => {});
          break;
      }
    });
    window.matchMedia?.("(prefers-color-scheme: dark)").addEventListener?.("change", () => {
      const theme = get().settings?.general.theme;
      if (theme) applyTheme(theme);
    });
  };

  // ---- data loaders ----

  const refreshConversations = async () => {
    const epoch = chatDeleteEpoch;
    try {
      const conversations = await call<Conversation[]>("list_conversations");
      if (epoch !== chatDeleteEpoch) return;
      set({ conversations });
    } catch {
      /* keep existing list */
    }
  };

  const refreshStats = async () => {
    try {
      const stats = await call<DataStats>("get_stats");
      set({ stats });
    } catch {
      /* ignore */
    }
  };

  const refreshActions = async () => {
    try {
      const actions = await call<ActionRecord[]>("list_actions", { limit: 50 });
      set({ actions });
    } catch {
      /* ignore */
    }
  };

  const refreshVoiceStatus = async () => {
    try {
      const voiceStatus = await call<VoiceStatus>("get_voice_status");
      set({ voiceStatus });
    } catch {
      /* ignore */
    }
  };

  const refreshAudioInputs = async (): Promise<void> => {
    try {
      const audioInputs = await call<AudioInputs>("list_audio_inputs");
      set({ audioInputs });
    } catch (e) {
      set({
        audioInputs: {
          devices: [],
          default_id: null,
          default_name: null,
          detail: errorMessage(e),
        },
      });
    }
  };

  const refreshAudioOutputs = async (): Promise<void> => {
    try {
      const audioOutputs = await call<AudioOutputs>("list_audio_outputs");
      set({ audioOutputs });
    } catch (e) {
      set({
        audioOutputs: {
          devices: [],
          default_id: null,
          default_name: null,
          detail: errorMessage(e),
        },
      });
    }
  };

  const refreshOllama = async (url?: string) => {
    set({ loadingOllama: true });
    try {
      const status = await call<OllamaStatus>("get_ollama_status", { url: url ?? null });
      set({ ollama: status, loadingOllama: false });
      return status;
    } catch (e) {
      const msg = errorMessage(e);
      const status: OllamaStatus = {
        connected: false,
        url: url ?? get().settings?.ai.ollama_url ?? "",
        version: null,
        models: [],
        error: msg,
      };
      set({ ollama: status, loadingOllama: false });
      return status;
    }
  };

  const refreshMemories = async () => {
    const { memoryQuery, memoryCategory } = get();
    set({ memoriesLoading: true });
    try {
      const memories = await call<Memory[]>("list_memories", {
        query: memoryQuery.trim() || null,
        category: memoryCategory === "all" ? null : memoryCategory,
      });
      set({ memories, memoriesLoading: false });
    } catch (e) {
      set({ memoriesLoading: false });
      toast(errorMessage(e), "error");
    }
  };

  // ---- public actions ----

  return {
    page: "home",
    sidebarOpen: true,
    paletteOpen: false,
    ready: false,
    initError: null,

    settings: null,
    appInfo: null,
    ollama: null,
    loadingOllama: false,
    stats: null,

    conversations: [],
    activeConversationId: null,
    messages: [],
    messagesLoading: false,
    sending: false,
    stream: null,
    approvals: [],
    chatError: null,
    notices: [],

    draft: "",
    composerUseScreen: false,
    composerUseTools: true,
    pendingImages: [],

    toast: null,

    memories: [],
    memoriesLoading: false,
    memoryQuery: "",
    memoryCategory: "all",

    taskPlan: null,
    desktopContext: null,
    contextLoading: false,
    diagnostics: null,
    diagnosticsLoading: false,
    pluginsStatus: null,
    pluginsLoading: false,

    capture: null,
    captureLoading: false,
    analysis: null,
    analysisLoading: false,
    analysisError: null,
    actions: [],
    uiBusy: null,

    voiceStatus: null,
    audioInputs: null,
    audioOutputs: null,
    voiceDraft: "",
    voiceError: null,
    isListening: false,
    listeningMode: null,
    sttPartial: "",
    finalizing: false,
    continuous: false,
    observation: null,
    observationAt: null,
    observationPaused: false,
    observationBusy: false,
    observationError: null,
    observeOn: false,
    observeActive: false,
    voiceCapture: null,
    wakeActive: false,
    wakeLastHeard: "",
    wakeTrigger: null,

    speaking: false,
    speakingMessageId: null,
    speechError: null,
    speechState: "idle",
    speechErrorKind: null,

    init: async () => {
      if (initialized) return;
      initialized = true;
      if (!isTauri()) {
        set({ ready: true });
        return;
      }
      try {
        await attachListeners();
        if (!deviceChangeBound && navigator.mediaDevices?.addEventListener) {
          deviceChangeBound = true;
          navigator.mediaDevices.addEventListener("devicechange", () => {
            void refreshAudioInputs();
            void refreshAudioOutputs();
          });
        }
        const [settings, appInfo, stats] = await Promise.all([
          call<Settings>("get_settings"),
          call<AppInfo>("get_app_info"),
          call<DataStats>("get_stats"),
        ]);
        set({ settings, appInfo, stats });
        applyTheme(settings.general.theme);
        await Promise.all([
          refreshConversations(),
          refreshStats(),
          refreshActions(),
          refreshMemories(),
          refreshVoiceStatus(),
          refreshAudioInputs(),
          refreshAudioOutputs(),
          refreshOllama(),
        ]);
        // Sidebar: collapse by default on narrow windows so the chat has room.
        if (window.innerWidth < 1120) set({ sidebarOpen: false });
        set({ ready: true });
      } catch (e) {
        set({ ready: true, initError: errorMessage(e) });
      }
    },

    setPage: (page) => set({ page }),
    toggleSidebar: () => set((s) => ({ sidebarOpen: !s.sidebarOpen })),
    setSidebar: (open) => set({ sidebarOpen: open }),
    setPalette: (open) => set({ paletteOpen: open }),
    pushToast: (text, tone = "info") => toast(text, tone),
    clearToast: () => set({ toast: null }),

    refreshSettings: async () => {
      try {
        const settings = await call<Settings>("get_settings");
        set({ settings });
        applyTheme(settings.general.theme);
      } catch (e) {
        toast(errorMessage(e), "error");
      }
    },
    refreshOllama,
    refreshConversations,
    refreshStats,
    refreshActions,
    refreshVoiceStatus,
    refreshAudioInputs,
    refreshAudioOutputs,

    updateSettings: async (next) => {
      try {
        const saved = await call<Settings>("update_settings", { settings: next });
        set({ settings: saved });
        applyTheme(saved.general.theme);
        return saved;
      } catch (e) {
        toast(errorMessage(e), "error");
        return null;
      }
    },

    newChat: () => {
      set((state) => ({
        activeConversationId: null,
        messages: [],
        page: "home",
        draft: "",
        pendingImages: [],
        composerUseScreen: false,
        chatError: null,
        taskPlan: null,
        notices: state.notices.slice(-2),
      }));
    },

    openConversation: async (id) => {
      set((state) => ({
        page: "home",
        activeConversationId: id,
        messages: [],
        messagesLoading: true,
        chatError: null,
        // Keep a live or just-finished plan only when it belongs to this chat.
        taskPlan: state.taskPlan?.conversationId === id ? state.taskPlan : null,
      }));
      try {
        const messages = await call<Message[]>("get_messages", { conversationId: id });
        if (get().activeConversationId === id) set({ messages, messagesLoading: false });
      } catch (e) {
        set({ messagesLoading: false });
        toast(errorMessage(e), "error");
      }
    },

    sendMessage: async (opts) => {
      const state = get();
      if (!state.settings) return false;
      if (state.sending) return false;
      if (state.stream) {
        toast("Sollstice is still replying. Stop that reply or wait for it to finish before sending another message.", "info");
        return false;
      }
      const text = (opts?.text ?? state.draft).trim();
      const ai = state.settings.ai;
      const cloud = ai.provider === "openai";
      const images = state.pendingImages.map((img) => img.base64);
      const wantsScreen = opts?.useScreen ?? state.composerUseScreen;
      if (cloud && (images.length > 0 || wantsScreen)) {
        toast("Screenshots and images are only analysed locally. Switch the AI provider to Local Ollama in Settings → AI engine, or send without them.", "info");
        return false;
      }
      const useScreen = wantsScreen && !cloud;
      const useTools = opts?.useTools ?? state.composerUseTools;
      if (!text && images.length === 0 && !useScreen) {
        toast("Write a message, attach an image, or turn on Use screen.", "info");
        return false;
      }
      const selectedModel = cloud ? ai.cloud_model.trim() : ai.model.trim();
      if (!selectedModel) {
        toast(
          ai.provider === "openai"
            ? "Enter a cloud model name in Settings → AI, or switch the provider back to local Ollama."
            : "Choose an AI model first in Settings → AI (or finish setup).",
          "error",
        );
        set({ page: "settings" });
        return false;
      }
      const targetConversation = state.activeConversationId;
      // In continuous mode with active screen observation, send the latest
      // local observation along so Sollstice knows what is on screen without
      // being told. Stale, paused or skipped observations are left out.
      const observation = currentObservationContext(state);
      const epoch = chatDeleteEpoch;
      pendingSendEpoch = epoch;
      set({ sending: true });
      try {
        const request = call<SendChatResponse>("send_chat", {
          conversationId: targetConversation,
          content: text,
          images,
          useScreen,
          useTools,
          observation,
        });
        pendingSendChat = request;
        let response: SendChatResponse;
        try {
          response = await request;
        } finally {
          if (pendingSendChat === request) pendingSendChat = null;
        }
        if (epoch !== chatDeleteEpoch) {
          // Chats were deleted while this message was being prepared. Cancel
          // any run the backend started and keep the empty state.
          markStaleRun(response.run_id);
          void call("cancel_chat", { runId: response.run_id }).catch(() => {});
          set({ sending: false });
          return false;
        }
        runEpochs.set(response.run_id, epoch);
        const current = get();
        // If the user switched chats while the screenshot was being captured,
        // leave the newly selected chat alone. Its history is already stored.
        const stillActive =
          targetConversation === null
            ? current.activeConversationId === null || current.activeConversationId === response.conversation_id
            : current.activeConversationId === response.conversation_id;
        const endedEarly = finishedRuns.has(response.run_id);
        set({
          sending: false,
          activeConversationId: stillActive ? response.conversation_id : current.activeConversationId,
          messages: stillActive
            ? targetConversation === null
              ? [response.user_message]
              : [...current.messages, response.user_message]
            : current.messages,
          draft: stillActive ? "" : current.draft,
          pendingImages: stillActive ? [] : current.pendingImages,
          stream: endedEarly
            ? null
            : current.stream?.runId === response.run_id
              ? current.stream
              : { runId: response.run_id, conversationId: response.conversation_id, phase: "thinking", step: 0 },
          taskPlan: stillActive ? null : current.taskPlan,
          chatError: stillActive ? null : current.chatError,
          notices: current.notices.filter((n) => n.conversationId !== response.conversation_id),
        });
        upsertConversation(response.conversation);
        void get().refreshStats();
        if (endedEarly) {
          // The whole run finished before this reply arrived: show the stored
          // messages so the answer is visible without reopening the chat.
          finishedRuns.delete(response.run_id);
          const convId = response.conversation_id;
          if (get().activeConversationId === convId) {
            try {
              const messages = await call<Message[]>("get_messages", { conversationId: convId });
              if (get().activeConversationId === convId) set({ messages, messagesLoading: false });
            } catch {
              // The conversation list refresh still shows the stored reply.
            }
          }
        }
        return true;
      } catch (e) {
        if (epoch !== chatDeleteEpoch) {
          set({ sending: false });
          return false;
        }
        set({ sending: false });
        toast(errorMessage(e), "error");
        return false;
      }
    },

    cancelRun: async () => {
      const stream = get().stream;
      if (!stream) return;
      try {
        await call("cancel_chat", { runId: stream.runId });
      } catch (e) {
        toast(errorMessage(e), "error");
      }
    },

    resolveApproval: async (requestId, approved) => {
      set((state) => ({ approvals: state.approvals.filter((a) => a.request_id !== requestId) }));
      try {
        await call("resolve_approval", { requestId, approved });
      } catch (e) {
        toast(errorMessage(e), "error");
      }
    },

    deleteConversation: async (id) => {
      const state = get();
      if (state.stream?.conversationId === id) {
        try {
          await call("cancel_chat", { runId: state.stream.runId });
        } catch {
          /* the run may already be ending */
        }
      }
      try {
        await call("delete_conversation", { id });
        set((s) => ({ conversations: s.conversations.filter((c) => c.id !== id) }));
        if (get().activeConversationId === id) get().newChat();
        void get().refreshStats();
      } catch (e) {
        toast(errorMessage(e), "error");
      }
    },

    deleteAllConversations: async () => {
      chatDeleteEpoch += 1;
      const before = get();
      for (const id of runEpochs.keys()) markStaleRun(id);
      runEpochs.clear();
      if (before.stream) markStaleRun(before.stream.runId);
      if (before.continuous) before.endContinuous();
      else if (before.speaking) before.stopSpeaking();
      // Let an in-flight send_chat finish registering its run (for example
      // while a screenshot is being captured), so the backend cancels that
      // run and removes its conversation in the same delete.
      if (pendingSendChat) {
        try {
          await pendingSendChat;
        } catch {
          /* sendMessage handles the failure */
        }
      }
      const stream = get().stream;
      if (stream) {
        try {
          await call("cancel_chat", { runId: stream.runId });
        } catch {
          /* the run may already be ending */
        }
      }
      try {
        await call("delete_all_conversations");
        // Keep the current page: deleting chats from Memory or Settings does
        // not navigate away. Home shows its greeting because no chat is active.
        set({
          conversations: [],
          activeConversationId: null,
          messages: [],
          messagesLoading: false,
          stream: null,
          sending: false,
          approvals: [],
          chatError: null,
          taskPlan: null,
          draft: "",
          pendingImages: [],
          composerUseScreen: false,
          notices: [],
        });
        void get().refreshStats();
      } catch (e) {
        toast(errorMessage(e), "error");
      }
    },

    renameConversation: async (id, title) => {
      const clean = title.trim();
      if (!clean) return false;
      try {
        await call("rename_conversation", { id, title: clean });
        set((state) => ({
          conversations: state.conversations.map((c) => (c.id === id ? { ...c, title: clean } : c)),
        }));
        return true;
      } catch (e) {
        toast(errorMessage(e), "error");
        return false;
      }
    },

    setDraft: (text) => set({ draft: text }),
    setComposerUseScreen: (value) => set({ composerUseScreen: value }),
    setComposerUseTools: (value) => set({ composerUseTools: value }),

    addPendingImages: async (files) => {
      const state = get();
      const room = 6 - state.pendingImages.length;
      if (room <= 0) {
        toast("You can attach up to 6 images to one message.", "info");
        return;
      }
      const accepted: PendingImage[] = [];
      for (const file of files.slice(0, room)) {
        if (!file.type.startsWith("image/")) {
          toast(`"${file.name}" is not an image. Attach PNG, JPEG or WebP files.`, "error");
          continue;
        }
        if (file.size > 12 * 1024 * 1024) {
          toast(`"${file.name}" is larger than 12 MB.`, "error");
          continue;
        }
        try {
          const dataUrl = await new Promise<string>((resolve, reject) => {
            const reader = new FileReader();
            reader.onload = () => resolve(String(reader.result ?? ""));
            reader.onerror = () => reject(new Error("Could not read the image."));
            reader.readAsDataURL(file);
          });
          const idx = dataUrl.indexOf(",");
          accepted.push({
            id: `${Date.now()}-${Math.random()}`,
            name: file.name,
            dataUrl,
            base64: idx >= 0 ? dataUrl.slice(idx + 1) : dataUrl,
            mime: file.type,
          });
        } catch (e) {
          toast(errorMessage(e), "error");
        }
      }
      if (accepted.length) set((s) => ({ pendingImages: [...s.pendingImages, ...accepted].slice(0, 6) }));
    },

    removePendingImage: (id) => set((state) => ({ pendingImages: state.pendingImages.filter((p) => p.id !== id) })),
    clearPendingImages: () => set({ pendingImages: [] }),
    dismissChatError: () => set({ chatError: null }),

    setMemoryQuery: (query) => set({ memoryQuery: query }),
    setMemoryCategory: (category) => set({ memoryCategory: category }),
    refreshMemories,

    refreshDesktopContext: async (includeElements = false) => {
      const settings = get().settings;
      if (!settings || !settings.ai.context_enabled) {
        set({ desktopContext: null });
        return;
      }
      set({ contextLoading: true });
      try {
        const ctx = await call<DesktopContext>("get_desktop_context", {
          includeElements: includeElements || false,
          includeOpenApps: null,
        });
        set({ desktopContext: ctx, contextLoading: false });
      } catch {
        // Context is optional: stay quiet when the desktop cannot be read.
        set({ desktopContext: null, contextLoading: false });
      }
    },

    runDiagnostics: async () => {
      if (get().diagnosticsLoading) return get().diagnostics;
      set({ diagnosticsLoading: true });
      try {
        const report = await call<DiagnosticsReport>("run_diagnostics");
        set({ diagnostics: report, diagnosticsLoading: false });
        return report;
      } catch (e) {
        set({ diagnosticsLoading: false });
        toast(errorMessage(e), "error");
        return null;
      }
    },

    refreshPlugins: async (refresh = true) => {
      if (get().pluginsLoading) return get().pluginsStatus;
      set({ pluginsLoading: true });
      if (!refresh) {
        try {
          const status = await call<PluginsStatus>("get_plugins_status");
          set({ pluginsStatus: status, pluginsLoading: false });
          return status;
        } catch (e) {
          set({ pluginsLoading: false });
          toast(errorMessage(e), "error");
          return null;
        }
      }
      return runPluginsCommand("refresh_plugins", undefined, set, toast);
    },
    installPlugin: async (path) => (await runPluginsCommand("install_plugin", { path }, set, toast)) !== null,
    installExamplePlugin: async () => (await runPluginsCommand("install_example_plugin", undefined, set, toast)) !== null,
    uninstallPlugin: async (id) => (await runPluginsCommand("uninstall_plugin", { id }, set, toast)) !== null,
    setPluginEnabled: async (id, enabled) => {
      await runPluginsCommand("set_plugin_enabled", { id, enabled }, set, toast);
    },
    setPluginPermission: async (plugin, permission, approved) => {
      const current = plugin.permissions.filter((p) => p.approved).map((p) => p.id);
      const next = approved ? Array.from(new Set([...current, permission])) : current.filter((p) => p !== permission);
      const status = await runPluginsCommand("set_plugin_permissions", { id: plugin.id, permissions: next }, set, toast);
      if (status && !approved && plugin.enabled) {
        const updated = status.plugins.find((p) => p.id === plugin.id);
        if (updated && !updated.approved) {
          toast(`${plugin.name} was stopped because it needs every permission it lists.`, "info");
        }
      }
    },
    setPluginSetting: async (id, key, value) =>
      (await runPluginsCommand("set_plugin_settings", { id, key, value }, set, toast)) !== null,
    setPluginToolEnabled: async (pluginId, tool, enabled) => {
      await runPluginsCommand("set_plugin_tool_enabled", { pluginId, tool, enabled }, set, toast);
    },
    runPluginCommand: async (id, commandId) => {
      try {
        return await call<PluginCommandResult>("run_plugin_command", { id, commandId });
      } catch (e) {
        toast(errorMessage(e), "error");
        return null;
      }
    },
    addMcpServer: async (config) => (await runPluginsCommand("add_mcp_server", { config }, set, toast)) !== null,
    addExampleMcpServer: async () => (await runPluginsCommand("add_example_mcp_server", undefined, set, toast)) !== null,
    removeMcpServer: async (id) => {
      await runPluginsCommand("remove_mcp_server", { id }, set, toast);
    },
    setMcpEnabled: async (id, enabled) => {
      await runPluginsCommand("set_mcp_enabled", { id, enabled }, set, toast);
    },
    updateMcpServer: async (id, config) =>
      (await runPluginsCommand("update_mcp_server", { id, config }, set, toast)) !== null,
    setMcpAuth: async (id, token) =>
      (await runPluginsCommand("set_mcp_auth", { id, token }, set, toast)) !== null,
    clearMcpAuth: async (id) => {
      await runPluginsCommand("clear_mcp_auth", { id }, set, toast);
    },
    setMcpToolEnabled: async (serverId, tool, enabled) => {
      await runPluginsCommand("set_mcp_tool_enabled", { serverId, tool, enabled }, set, toast);
    },

    addMemory: async (content, category) => {
      try {
        await call<Memory>("add_memory", { content, category });
        await get().refreshMemories();
        void get().refreshStats();
        toast("Memory saved.", "success");
        return true;
      } catch (e) {
        toast(errorMessage(e), "error");
        return false;
      }
    },

    updateMemory: async (id, patch, toastOnEdit = false) => {
      try {
        await call<Memory>("update_memory", {
          id,
          content: patch.content ?? null,
          category: patch.category ?? null,
          pinned: patch.pinned ?? null,
        });
        await get().refreshMemories();
        if (toastOnEdit) toast("Memory updated.", "success");
        return true;
      } catch (e) {
        toast(errorMessage(e), "error");
        return false;
      }
    },

    deleteMemory: async (id) => {
      try {
        await call("delete_memory", { id });
        await get().refreshMemories();
        void get().refreshStats();
        toast("Memory deleted.", "success");
      } catch (e) {
        toast(errorMessage(e), "error");
      }
    },

    captureScreen: async () => {
      if (get().captureLoading) return null;
      set({ captureLoading: true });
      try {
        const capture = await call<ScreenCapture>("capture_screen");
        set({ capture, captureLoading: false });
        return capture;
      } catch (e) {
        set({ captureLoading: false });
        toast(errorMessage(e), "error");
        return null;
      }
    },

    analyzeScreen: async (question) => {
      // One capture at a time: the backend also serialises captures, but the
      // quick questions must not start one while a capture is still running.
      if (get().analysisLoading || get().captureLoading) return null;
      set({ analysisLoading: true, analysisError: null });
      try {
        const analysis = await call<ScreenAnalysis>("analyze_screen", { question: question.trim() || null });
        set({ analysis, capture: analysis.capture, analysisLoading: false });
        return analysis;
      } catch (e) {
        const msg = errorMessage(e);
        set({ analysisLoading: false, analysisError: msg });
        return null;
      }
    },

    runUiAction: async (kind, args) => {
      set({ uiBusy: kind });
      try {
        const result = await call<ActionResult>("ui_action", { kind, args });
        set({ uiBusy: null });
        return result;
      } catch (e) {
        const msg = errorMessage(e);
        set({ uiBusy: null });
        toast(msg, "error");
        return { ok: false, summary: msg, output: msg, denied: false };
      }
    },

    setVoiceDraft: (text) => set({ voiceDraft: text }),
    setVoiceError: (text) => set({ voiceError: text }),
    clearVoiceCapture: () => set({ voiceCapture: null }),
    sendVoiceDraft: async () => {
      const state = get();
      const text = (state.voiceDraft || state.voiceCapture?.text || "").trim();
      if (!text) {
        toast("Nothing to send yet. Use the microphone first.", "info");
        return;
      }
      const ok = await get().sendMessage({ text });
      if (ok) {
        set({ voiceDraft: "", voiceCapture: null, page: "home" });
      }
    },

    startListening,
    stopListening,
    cancelCapture,
    holdStart,
    holdEnd,
    holdCancel,
    toggleMic,
    toggleContinuous,
    endContinuous,
    syncObservation,
    toggleObservationPause,
    observeNow,
    interruptAll,
    stopTask,
    clearVoiceErrors,
    startWake,
    stopWake,
    speakText,
    stopSpeaking,

    clearAllData: async () => {
      chatDeleteEpoch += 1;
      const before = get();
      for (const id of runEpochs.keys()) markStaleRun(id);
      runEpochs.clear();
      if (before.stream) markStaleRun(before.stream.runId);
      if (before.continuous) before.endContinuous();
      else if (before.speaking) before.stopSpeaking();
      if (pendingSendChat) {
        try {
          await pendingSendChat;
        } catch {
          /* sendMessage handles the failure */
        }
      }
      try {
        await call("clear_all_data");
        set({ stream: null, sending: false, approvals: [], activeConversationId: null, messages: [], conversations: [], chatError: null, taskPlan: null, notices: [], capture: null, analysis: null, analysisError: null, actions: [] });
        await Promise.all([get().refreshConversations(), get().refreshStats(), get().refreshActions(), get().refreshMemories()]);
        toast("All conversations, memories and actions were deleted. Settings were kept.", "success");
      } catch (e) {
        toast(errorMessage(e), "error");
      }
    },
    refreshMemoriesAfterClear: () => {
      void get().refreshMemories();
    },
  };
});

// ---------------------------------------------------------------------------
// Dynamic Island state publisher
// ---------------------------------------------------------------------------

/** Text of the latest automatic screen observation when it is fresh enough to
 *  use as context for the next message. */
function currentObservationContext(s: AppStore): string | null {
  if (!s.observeActive || s.observationPaused) return null;
  const obs = s.observation;
  const at = s.observationAt;
  if (!obs || !at || obs.skipped) return null;
  const interval = Math.max(2, Math.min(60, s.settings?.privacy.observe_interval_secs ?? 5)) * 1000;
  const age = Date.now() - at;
  if (age > interval * 2 + 5000) return null;
  const body = (obs.description || obs.summary || "").trim();
  if (!body) return null;
  const app = obs.active_app || "unknown app";
  const title = obs.active_title || "(untitled)";
  const lines = [
    `Observed ${Math.max(1, Math.round(age / 1000))} s ago${obs.note ? ` (${obs.note})` : ""}.`,
    `Active window: “${title}” (${app}).`,
    body,
  ];
  return lines.join("\n").slice(0, 3000);
}

/** What kind of desktop input a tool name uses, for the island indicator. */
function controlKindFor(name: string | undefined | null): string | null {
  switch (name) {
    case "move_mouse":
    case "click":
    case "scroll":
    case "drag":
      return "mouse";
    case "type_text":
    case "press_key":
      return "keyboard";
    case "ui_control":
      return "UI control";
    case "manage_window":
    case "open_application":
      return "window";
    default:
      return null;
  }
}

function summarizeToolArguments(args: unknown): string {
  if (!args) return "";
  try {
    const text = typeof args === "string" ? args : JSON.stringify(args);
    return text.length > 160 ? `${text.slice(0, 157)}…` : text;
  } catch {
    return "";
  }
}

/** Build the full snapshot the floating island renders. */
export function buildIslandState(s: AppStore): IslandState {
  const voice = s.settings?.voice;
  const overlay = s.settings?.overlay;
  const messages = s.messages;
  const streaming = [...messages].reverse().find((m) => m.role === "assistant" && m.streaming);
  const lastAssistant = [...messages].reverse().find((m) => m.role === "assistant" && m.content.trim());
  const lastUser = [...messages].reverse().find((m) => m.role === "user" && m.content.trim());
  const runningTool = [...messages].reverse().find((m) => m.role === "tool" && m.meta.status === "running");
  const lastTool = [...messages].reverse().find((m) => m.role === "tool");
  const approval = s.approvals[0];

  const rawError = s.voiceError ?? s.speechError ?? s.chatError?.text ?? null;
  // "No speech was recognised" is a normal outcome of pressing talk in a quiet
  // room, not a failure: show it as a calm notice instead of a red error state.
  const benignNotice = rawError && /^no speech was recognised/i.test(rawError) ? rawError : null;
  const error = benignNotice ? null : rawError;
  const finalizing = s.finalizing || (s.isListening && s.listeningMode === "hold" && holdEnded);

  let phase: IslandPhase = "idle";
  if (s.isListening) {
    // Partial words still arrive while the microphone is live, so the phase
    // stays "listening" until the capture is finalising.
    phase = finalizing ? "transcribing" : "listening";
  } else if (finalizing) {
    phase = "transcribing";
  } else if (s.speaking) {
    phase = "speaking";
  } else if (s.stream) {
    phase = s.stream.phase === "tool" || s.stream.phase === "waiting_approval" ? "executing" : "thinking";
  } else if (error) {
    phase = "error";
  }

  let task: IslandTask | null = null;
  if (s.stream) {
    if (approval) {
      task = { name: approval.name, summary: `${approval.title}: ${approval.summary}`, status: "running" };
    } else if (runningTool) {
      task = {
        name: runningTool.tool_name ?? "tool",
        summary: summarizeToolArguments(runningTool.meta.arguments) || "Running…",
        status: "running",
      };
    } else if (s.stream.phase === "tool") {
      task = { name: "task", summary: "Working on your request…", status: "running" };
    } else if (
      lastTool &&
      (lastTool.meta.status === "done" || lastTool.meta.status === "error" || lastTool.meta.status === "denied")
    ) {
      task = {
        name: lastTool.tool_name ?? "tool",
        summary: String(lastTool.meta.summary ?? ""),
        status: lastTool.meta.status as IslandTask["status"],
      };
    }
  }

  const history: IslandHistoryItem[] = messages
    .filter((m) => (m.role === "user" || m.role === "assistant") && m.content.trim())
    .slice(-30)
    .map((m) => ({
      id: m.id,
      role: m.role as "user" | "assistant",
      // The island shows the complete message; its cards scroll long text.
      text: m.content,
      at: m.created_at,
    }));

  // Do not slice replies or prompts here: the Dynamic Island renders the full
  // text and scrolls inside its cards, so messages are never cut off.
  const response = streaming?.content || lastAssistant?.content || "";
  const command = lastUser?.content ?? s.sttPartial ?? "";
  const conversation = s.conversations.find((c) => c.id === s.activeConversationId);

  return {
    phase,
    listening: s.isListening,
    finalizing,
    mode: s.listeningMode,
    partial: s.sttPartial,
    command,
    response,
    responseStreaming: !!streaming && !!s.stream,
    speaking: s.speaking,
    canInterrupt: s.speaking || !!s.stream,
    canStopTask: !!s.stream,
    task,
    plan: s.taskPlan,
    error: phase === "error" ? error : null,
    notice: phase === "idle" ? benignNotice : null,
    continuous: s.continuous,
    observing: s.observeActive,
    observationPaused: s.observeOn && s.observationPaused,
    control: controlKindFor(approval?.name ?? runningTool?.tool_name),
    voiceOnly: !!voice?.voice_only_mode,
    ttsEnabled: !!voice?.tts_enabled,
    conversationId: s.activeConversationId,
    conversationTitle: conversation?.title ?? (s.activeConversationId ? "Conversation" : "New conversation"),
    history,
    updatedAt: Date.now(),
    opacity: overlay?.opacity ?? 96,
    animations: overlay?.animations ?? "full",
    autoCollapse: overlay?.auto_collapse ?? true,
    autoCollapseSeconds: overlay?.auto_collapse_seconds ?? 8,
  };
}

let islandTimer: number | null = null;
let islandLastSent = 0;

function scheduleIslandPublish() {
  if (typeof window === "undefined") return;
  if (islandTimer !== null) return;
  const wait = Math.max(0, 50 - (Date.now() - islandLastSent));
  islandTimer = window.setTimeout(() => {
    islandTimer = null;
    islandLastSent = Date.now();
    if (!isTauri()) return;
    void emitEvent("island:state", buildIslandState(useStore.getState()));
  }, wait);
}

useStore.subscribe(() => scheduleIslandPublish());

// Start, stop and reschedule automatic screen observation when continuous mode,
// the Screen Observation settings or the provider change. This is the single
// place that reacts to continuous mode ending, however it ends (button,
// shortcut, error or stop task): observation stops and its timer is cleared.
let lastObservationKey = "";
useStore.subscribe((s) => {
  const key = [
    s.continuous,
    s.ready,
    s.settings?.privacy.observe_screen_continuous,
    s.settings?.privacy.observe_interval_secs,
    s.settings?.privacy.allow_screen_capture,
    s.settings?.ai.provider,
    s.settings?.ai.cloud_share_context,
  ].join("|");
  if (key === lastObservationKey) return;
  lastObservationKey = key;
  s.syncObservation();
});

// Re-export event payload types for components that listen directly (Settings pull progress).
export type { PullDone, PullProgress };
