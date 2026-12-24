// Types shared with the Rust backend. Keep in sync with src-tauri/src/models.rs,
// src-tauri/src/settings.rs and the event payloads in src-tauri/src/agent.rs.

export type Page = "home" | "computer" | "memory" | "voice" | "plugins" | "settings";

export interface GeneralSettings {
  display_name: string;
  theme: "dark" | "light" | "system";
  onboarding_complete: boolean;
}

export type AiProvider = "ollama" | "openai";

export interface AiSettings {
  ollama_url: string;
  model: string;
  vision_model: string;
  /** Small local model for background jobs such as memory extraction. Empty = chat model. */
  utility_model: string;
  /** "ollama" is local on this PC; "openai" is an optional cloud provider. */
  provider: AiProvider;
  cloud_base_url: string;
  cloud_model: string;
  /** Cloud only, off by default: send saved memories to the cloud provider. */
  cloud_share_memory: boolean;
  /** Cloud only, off by default: send desktop context to the cloud provider. */
  cloud_share_context: boolean;
  context_enabled: boolean;
  context_include_apps: boolean;
  context_include_elements: boolean;
  temperature: number;
  num_ctx: number;
  max_steps: number;
  stream: boolean;
  tool_calling: boolean;
  system_prompt: string;
}

export interface MemorySettings {
  enabled: boolean;
  auto_extract: boolean;
  max_injected: number;
  track_app_usage: boolean;
}

export interface ToolSettings {
  terminal_enabled: boolean;
  code_execution_enabled: boolean;
}

export interface PrivacySettings {
  allow_screen_capture: boolean;
  hide_window_on_capture: boolean;
  save_screenshots: boolean;
  confirm_clicks: boolean;
  confirm_typing: boolean;
  confirm_launch: boolean;
  confirm_files: boolean;
  /** Approved automatically for routine reads, folder creation, registered apps and links when true. */
  auto_allow_permissions: boolean;
  /** Look at the screen automatically while continuous conversation is on, only when it changes. */
  observe_screen_continuous: boolean;
  /** Seconds between automatic screen checks (one of 2, 3, 5, 10, 15, 30). */
  observe_interval_secs: number;
}

export type TtsProvider = "windows" | "openai" | "gemini";

export interface VoiceSettings {
  /** "local" = bundled Whisper engine (offline default), "openai" = OpenAI-compatible endpoint. */
  stt_provider: "local" | "openai";
  /** Local Whisper model id: "large-v3-turbo" or "small". */
  stt_model: string;
  tts_provider: TtsProvider;
  /** Master switch for spoken output. Independent of dictation. */
  tts_enabled: boolean;
  /** Master switch for microphone input. Independent of text-to-speech. */
  dictation_enabled: boolean;
  /** Windows Core Audio endpoint ID of the chosen microphone. Empty follows the Windows default; a missing device falls back to the default. */
  input_device_id: string;
  /** Windows Core Audio endpoint ID of the chosen speakers or headphones for every TTS provider. Empty follows the Windows default; a missing device falls back to the default. */
  output_device_id: string;
  voice_name: string;
  /** Windows SAPI rate, -10..10. */
  rate: number;
  /** Cloud speaking speed, 0.5..2.0. */
  speed: number;
  /** Output volume for every TTS provider, 0..100. */
  volume: number;
  auto_speak: boolean;
  /** Voice-only conversation: replies are spoken and the island stays compact. */
  voice_only_mode: boolean;
  wake_word_enabled: boolean;
  wake_word: string;
  wake_auto_send: boolean;
  /** VAD: silence before an utterance is finished (ms). */
  vad_silence_ms: number;
  /** VAD: hard cap for one spoken utterance (seconds). */
  vad_max_seconds: number;
  gemini_model: string;
  gemini_voice: string;
  gemini_style: string;
  /** Base URL of the OpenAI-compatible speech provider. Its API key lives only in Windows Credential Manager. */
  openai_base_url: string;
  openai_tts_model: string;
  openai_tts_voice: string;
  openai_stt_model: string;
}

export interface ShortcutSettings {
  hold_to_talk: string;
  continuous_conversation: string;
  open_island: string;
  interrupt: string;
  toggle_mic: string;
  stop_task: string;
  open_history: string;
}

export interface OverlaySettings {
  enabled: boolean;
  position: "top-center" | "top-left" | "top-right" | "bottom-center" | "bottom-left" | "bottom-right" | "center";
  /** "primary", "cursor" or a monitor index as a string. */
  monitor: string;
  size: "compact" | "standard" | "large";
  /** 40..100 (%). */
  opacity: number;
  animations: "full" | "subtle" | "off";
  always_on_top: boolean;
  auto_collapse: boolean;
  auto_collapse_seconds: number;
  launch_at_startup: boolean;
  startup_view: "island" | "full";
}

export interface PluginState {
  enabled: boolean;
  /** Permissions the user approved. Must cover everything the manifest asks for. */
  approved_permissions: string[];
  /** Values for the settings fields the plugin exposes (plain values, no secrets). */
  settings: Record<string, unknown>;
  /** Tool names the user turned off. */
  disabled_tools: string[];
}

export interface McpServerConfig {
  id: string;
  name: string;
  transport: "stdio" | "http";
  command: string;
  args: string[];
  url: string;
  enabled: boolean;
  auth_header: string;
  trust_read_only: boolean;
  disabled_tools: string[];
}

export interface PluginSettings {
  plugins: Record<string, PluginState>;
  mcp_servers: McpServerConfig[];
}

export interface MobileSettings {
  enabled: boolean;
  port: number;
  bind_mode: "tailscale" | "localhost" | "custom";
  bind_addr: string;
}

export interface Settings {
  general: GeneralSettings;
  ai: AiSettings;
  privacy: PrivacySettings;
  voice: VoiceSettings;
  shortcuts: ShortcutSettings;
  overlay: OverlaySettings;
  memory: MemorySettings;
  tools: ToolSettings;
  plugins: PluginSettings;
  mobile: MobileSettings;
}

// ---------------------------------------------------------------------------
// Mobile Access
// ---------------------------------------------------------------------------

export interface MobileTailscaleInfo {
  detected: boolean;
  ip: string | null;
  note: string;
}

export interface MobileDeviceInfo {
  id: string;
  name: string;
  platform: string;
  created_at: string;
  last_seen: string;
  connected: boolean;
  expired: boolean;
}

export interface MobileActivityEntry {
  id: string;
  at: string;
  kind: string;
  message: string;
  device_id: string | null;
  device_name: string | null;
}

export interface MobileScreenStream {
  id: string;
  device_id: string;
  device_name: string;
  monitor: number | null;
  quality: number;
  max_width: number;
  fps: number;
  started_at: string;
}

export interface MobileStatus {
  enabled: boolean;
  running: boolean;
  bind_mode: string;
  bind_addr_setting: string;
  port: number;
  address: string | null;
  last_error: string | null;
  started_at: string | null;
  tailscale: MobileTailscaleInfo;
  devices: MobileDeviceInfo[];
  activity: MobileActivityEntry[];
  pairing_active: boolean;
  pairing_expires_in_secs: number;
  screen_streams: MobileScreenStream[];
  connected_clients: number;
}

export interface MobilePairingInfo {
  code: string;
  uri: string;
  qr_svg: string;
  host: string;
  port: number;
  expires_at: string;
  expires_in_secs: number;
  server_name: string;
}

// ---------------------------------------------------------------------------
// Plugins and MCP servers
// ---------------------------------------------------------------------------

export type ExtensionStatus = "disabled" | "needs_approval" | "connected" | "error";

export interface PermissionInfo {
  id: string;
  title: string;
  description: string;
  /** Sensitive permissions need extra care before they are approved. */
  sensitive: boolean;
  approved: boolean;
}

export interface PluginToolInfo {
  name: string;
  full_name: string;
  description: string;
  /** Effective approval: "none" or "always". */
  approval: string;
  disabled_by_user: boolean;
  /** True only when the plugin is connected, active and the tool is on. */
  available: boolean;
}

export interface PluginCommandInfo {
  id: string;
  title: string;
  description: string;
}

export interface SettingFieldInfo {
  key: string;
  label: string;
  type: "string" | "boolean" | "number" | "select";
  description: string;
  default: unknown;
  options: string[];
}

export interface PluginInfo {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  protocol: number;
  min_sollstice_version: string;
  permissions: PermissionInfo[];
  enabled: boolean;
  /** True when every requested permission is approved. */
  approved: boolean;
  connected: boolean;
  status: ExtensionStatus;
  error: string | null;
  path: string;
  tools: PluginToolInfo[];
  commands: PluginCommandInfo[];
  settings_schema: SettingFieldInfo[];
  settings_values: Record<string, unknown>;
}

export interface McpToolInfo {
  name: string;
  full_name: string;
  description: string;
  /** The server marked this tool with readOnlyHint. */
  read_only: boolean;
  disabled_by_user: boolean;
  /** Effective approval: "none" or "always". */
  approval: string;
}

export interface McpServerInfo {
  id: string;
  name: string;
  transport: "stdio" | "http" | string;
  command: string;
  args: string[];
  url: string;
  enabled: boolean;
  auth_header: string;
  has_token: boolean;
  /** Last four characters only; the token itself never leaves Credential Manager. */
  token_hint: string | null;
  trust_read_only: boolean;
  status: ExtensionStatus;
  connected: boolean;
  error: string | null;
  tools: McpToolInfo[];
  protocol_version: string | null;
  server_name: string | null;
}

export interface PluginsStatus {
  plugins: PluginInfo[];
  mcp_servers: McpServerInfo[];
  plugin_tools_available: number;
  mcp_tools_available: number;
}

export interface PluginCommandResult {
  ok: boolean;
  output: string;
}

export interface McpServerInput {
  name: string;
  transport: "stdio" | "http";
  command: string;
  args: string[];
  url: string;
  auth_header: string;
  trust_read_only: boolean;
}

// ---------------------------------------------------------------------------
// Context, task plans, memory extraction and diagnostics
// ---------------------------------------------------------------------------

export interface OpenWindow {
  title: string;
  app: string;
  pid: number;
}

export interface UiElement {
  role: string;
  name: string;
  enabled: boolean;
  bounds: string;
}

export interface DesktopContext {
  active_app: string;
  active_title: string;
  active_pid: number;
  pointer_x: number;
  pointer_y: number;
  screen_width: number;
  screen_height: number;
  open_windows: OpenWindow[];
  elements: UiElement[];
  elements_note: string | null;
  captured_at: string;
}

export interface TaskStep {
  title: string;
  status: "pending" | "in_progress" | "done" | "failed" | "skipped";
}

export interface TaskPlan {
  goal: string;
  steps: TaskStep[];
  updated_at: string;
}

export type TaskPlanStatus = "running" | "completed" | "failed" | "stopped";

export interface TaskPlanView {
  runId: string | null;
  conversationId: string;
  goal: string;
  steps: TaskStep[];
  status: TaskPlanStatus;
  done: number;
  failed: number;
  skipped: number;
  total: number;
}

export interface TaskUpdateEvent {
  run_id: string;
  conversation_id: string;
  goal: string;
  steps: TaskStep[];
  status: TaskPlanStatus;
  done: number;
  failed: number;
  skipped: number;
  total: number;
}

export interface MemoryAutoSavedEvent {
  conversation_id: string;
  memories: Memory[];
}

export interface DiagCheck {
  id: string;
  group: string;
  title: string;
  status: "ok" | "warn" | "error" | "off";
  detail: string;
  fix: string | null;
  scope: "local" | "cloud" | "cloud-optional" | string;
}

export interface ToolSpecInfo {
  name: string;
  group: string;
  description: string;
  approval: "none" | "policy" | "always" | string;
  enabled: boolean;
  note: string | null;
}

export interface ErrorEntry {
  id: string;
  kind: string;
  message: string;
  created_at: string;
}

export interface DiagnosticsReport {
  generated_at: string;
  overall: "ok" | "warn" | "error";
  checks: DiagCheck[];
  recent_errors: ErrorEntry[];
  tools: ToolSpecInfo[];
  local_services: string[];
  cloud_services: string[];
}

export interface SecretStatus {
  configured: boolean;
  hint: string | null;
}

export interface ShortcutStatus {
  id: string;
  label: string;
  description: string;
  accelerator: string;
  active: boolean;
  registered: boolean;
  modifier_only: boolean;
  error: string | null;
  warnings: string[];
}

export interface ShortcutReport {
  hook_active: boolean;
  platform: string;
  hold_arm_ms: number;
  shortcuts: ShortcutStatus[];
}

export interface ShortcutTestStart {
  action: string;
  accelerator: string;
  timeout_ms: number;
}

export interface IslandMonitor {
  index: number;
  name: string;
  label: string;
  width: number;
  height: number;
  x: number;
  y: number;
  scale_factor: number;
  primary: boolean;
}

export interface OverlayGeometry {
  view: string;
  x: number;
  y: number;
  width: number;
  height: number;
  logical_width: number;
  logical_height: number;
  scale_factor: number;
  monitor: string;
  monitor_width: number;
  monitor_height: number;
  monitor_x: number;
  monitor_y: number;
  visible: boolean;
}

export interface TtsBeginEvent {
  id: string;
  provider: string;
  sample_rate: number;
  mime: string;
  model: string;
}

export interface TtsChunkEvent {
  id: string;
  pcm: string;
  seq: number;
}

export interface TtsDoneEvent {
  id: string;
  chunks: number;
  bytes: number;
}

export interface TtsFailEvent {
  id: string;
  error?: string;
}

// ---------------------------------------------------------------------------
// Dynamic Island
// ---------------------------------------------------------------------------

export type IslandPhase = "idle" | "listening" | "transcribing" | "thinking" | "speaking" | "executing" | "error";

export interface IslandHistoryItem {
  id: string;
  role: "user" | "assistant";
  text: string;
  at: string;
}

export interface IslandTask {
  name: string;
  summary: string;
  status: "running" | "done" | "error" | "denied";
}

export interface IslandState {
  phase: IslandPhase;
  /** Mic is capturing, or the final transcript is on its way. */
  listening: boolean;
  finalizing: boolean;
  mode: "hold" | "continuous" | "button" | "toggle" | null;
  partial: string;
  command: string;
  response: string;
  responseStreaming: boolean;
  speaking: boolean;
  canInterrupt: boolean;
  canStopTask: boolean;
  task: IslandTask | null;
  /** Multi-step task plan shown as checklist progress in the expanded island. */
  plan: TaskPlanView | null;
  error: string | null;
  /** Calm, non-error information such as "No speech was recognised". */
  notice: string | null;
  continuous: boolean;
  /** Automatic screen observation is active right now (continuous mode + setting on + not paused). */
  observing: boolean;
  /** Screen observation is configured for continuous mode but paused by the user. */
  observationPaused: boolean;
  /** What Sollstice is controlling right now: "mouse", "keyboard", "UI control", "window" or null. */
  control: string | null;
  voiceOnly: boolean;
  ttsEnabled: boolean;
  conversationId: string | null;
  conversationTitle: string;
  history: IslandHistoryItem[];
  updatedAt: number;
  opacity: number;
  animations: "full" | "subtle" | "off";
  autoCollapse: boolean;
  autoCollapseSeconds: number;
}

export interface IslandControlEvent {
  action: "hold-start" | "hold-end" | "hold-cancel" | "continuous-toggle" | "open-island" | "interrupt" | "toggle-mic" | "stop-task" | "open-history";
}

export interface IslandActionEvent {
  action: "microphone" | "continuous-toggle" | "interrupt" | "stop-task" | "dismiss-error" | "open-main" | "observation-toggle";
}

export interface AppInfo {
  version: string;
  os: string;
  data_dir: string;
  db_path: string;
}

export interface Conversation {
  id: string;
  title: string;
  created_at: string;
  updated_at: string;
  message_count: number;
  preview: string;
}

export interface FunctionCall {
  name: string;
  arguments: unknown;
}

export interface ToolCall {
  id?: string;
  function: FunctionCall;
}

export type MessageRole = "user" | "assistant" | "tool" | "system";

export interface MessageMeta {
  screenshot?: boolean;
  attachments?: number;
  tools?: boolean;
  tool_call_id?: string;
  ok?: boolean;
  denied?: boolean;
  summary?: string;
  status?: "running" | "done" | "error" | "denied";
  arguments?: unknown;
  step?: number;
  model?: string;
  error?: string;
  [key: string]: unknown;
}

export interface Message {
  id: string;
  conversation_id: string;
  role: MessageRole;
  content: string;
  images: string[];
  tool_calls: ToolCall[];
  tool_name: string | null;
  meta: MessageMeta;
  created_at: string;
  /** Client-only: this assistant turn is still streaming. */
  streaming?: boolean;
  /** Client-only: the model is in its thinking phase. */
  thinking?: boolean;
}

export interface Memory {
  id: string;
  content: string;
  category: string;
  source: string;
  pinned: boolean;
  created_at: string;
  updated_at: string;
}

export interface ActionRecord {
  id: string;
  kind: string;
  summary: string;
  approved: boolean;
  source: string;
  created_at: string;
}

export interface DataStats {
  conversations: number;
  messages: number;
  memories: number;
  actions: number;
  database_bytes: number;
  data_dir: string;
}

export interface OllamaModel {
  name: string;
  size: number;
  modified_at: string;
  family: string;
  parameter_size: string;
  quantization: string;
  capabilities: string[];
  supports_vision: boolean;
  supports_tools: boolean;
}

export interface OllamaStatus {
  connected: boolean;
  url: string;
  version: string | null;
  models: OllamaModel[];
  error: string | null;
}

export interface ModelInfo {
  capabilities: string[];
  context_length: number | null;
  supports_tools: boolean;
  supports_vision: boolean;
}

export interface CursorPosition {
  x: number;
  y: number;
}

export interface ActiveWindow {
  title: string;
  app: string;
  pid: number;
}

export interface MonitorInfo {
  name: string;
  /** Virtual-screen origin of the monitor in physical pixels. */
  x: number;
  y: number;
  width: number;
  height: number;
  scale_factor: number;
  primary: boolean;
}

export interface ScreenCapture {
  preview: string;
  width: number;
  height: number;
  monitor_name: string;
  scale_factor: number;
  active_window: ActiveWindow;
  monitors: MonitorInfo[];
  cursor: CursorPosition;
  captured_at: string;
  /** Virtual-screen origin of the captured monitor in physical pixels. */
  monitor_x: number;
  monitor_y: number;
}

/** Result of one automatic screen observation check during continuous mode. */
export interface ScreenObservation {
  /** False when the screen matched the previous check (no new capture work). */
  changed: boolean;
  summary: string;
  description: string;
  active_app: string;
  active_title: string;
  pointer_x: number;
  pointer_y: number;
  width: number;
  height: number;
  monitor_name: string;
  captured_at: string;
  elements_count: number;
  /** True when a Windows security or sign-in screen was in front and nothing was read. */
  skipped: boolean;
  note: string | null;
}

export interface ScreenAnalysis {
  answer: string;
  model: string;
  duration_ms: number;
  capture: ScreenCapture;
}

export interface ActionResult {
  ok: boolean;
  summary: string;
  output: string;
  denied: boolean;
}

export interface VoiceInfo {
  name: string;
  culture: string;
  gender: string;
}

export interface SpeechAudio {
  audio_base64: string;
  mime: string;
  provider: string;
}

export interface Transcript {
  text: string;
  provider: string;
  confidence: number | null;
}

export interface VoiceStatus {
  platform: string;
  local_tts_available: boolean;
  local_stt_available: boolean;
  voices: VoiceInfo[];
  detail: string | null;
}

/** One active Windows microphone with its stable Core Audio endpoint ID. */
export interface AudioInputDevice {
  id: string;
  name: string;
  is_default: boolean;
}

/** Microphones available for voice input, plus the current Windows default. */
export interface AudioInputs {
  devices: AudioInputDevice[];
  default_id: string | null;
  default_name: string | null;
  /** Why the list is empty: non-Windows platform or a helper error. */
  detail: string | null;
}

/** One active Windows speaker or headphone output with its stable Core Audio endpoint ID. */
export interface AudioOutputDevice {
  id: string;
  name: string;
  is_default: boolean;
}

/** Speakers and headphones available for speech output, plus the current Windows default. */
export interface AudioOutputs {
  devices: AudioOutputDevice[];
  default_id: string | null;
  default_name: string | null;
  /** Why the list is empty: non-Windows platform or a helper error. */
  detail: string | null;
}

export interface SendChatResponse {
  run_id: string;
  conversation_id: string;
  user_message: Message;
  conversation: Conversation;
}

// ---------------------------------------------------------------------------
// Event payloads
// ---------------------------------------------------------------------------

export interface ApprovalRequest {
  request_id: string;
  run_id: string;
  conversation_id: string;
  tool_call_id: string;
  name: string;
  title: string;
  summary: string;
  risk: string;
  arguments: unknown;
}

export interface TurnStartEvent {
  run_id: string;
  conversation_id: string;
  message_id: string;
  step: number;
  model: string;
}

export interface DeltaEvent {
  run_id: string;
  conversation_id: string;
  message_id: string;
  delta: string;
}

export interface ThinkingEvent {
  run_id: string;
  conversation_id: string;
  message_id: string;
}

export interface TurnSavedEvent {
  run_id: string;
  conversation_id: string;
  message_id: string;
}

export interface ToolStartEvent {
  run_id: string;
  conversation_id: string;
  tool_call_id: string;
  name: string;
  arguments: unknown;
}

export interface ToolResultEvent {
  run_id: string;
  conversation_id: string;
  tool_call_id: string;
  message_id: string;
  name: string;
  ok: boolean;
  denied: boolean;
  summary: string;
  output: string;
}

export interface ApprovalResolvedEvent {
  request_id: string;
  approved: boolean;
  tool_call_id: string;
}

export interface DoneEvent {
  run_id: string;
  conversation_id: string;
  stopped: boolean;
  error: string | null;
  steps: number;
}

export interface NoticeEvent {
  run_id: string;
  conversation_id: string;
  text: string;
}

export interface PullProgress {
  model: string;
  status: string;
  digest: string | null;
  total: number | null;
  completed: number | null;
  percent: number | null;
  done: boolean;
  error: string | null;
}

export interface PullDone {
  model: string;
  ok: boolean;
  error: string | null;
}

export type StreamPhase = "thinking" | "streaming" | "tool" | "waiting_approval";

export interface StreamState {
  runId: string;
  conversationId: string;
  phase: StreamPhase;
  step: number;
}

export interface ChatNotice {
  id: string;
  conversationId: string;
  text: string;
}

export interface PendingImage {
  id: string;
  name: string;
  dataUrl: string;
  base64: string;
  mime: string;
}

export interface ToastMessage {
  id: number;
  tone: "info" | "success" | "error";
  text: string;
}

// ---- Local Whisper speech engine -----------------------------------------

export interface SttModelInfo {
  id: string;
  label: string;
  description: string;
  size_bytes: number;
  installed: boolean;
  selected: boolean;
}

export interface SttEngineStatus {
  engine_installed: boolean;
  cuda_installed: boolean;
  engine_version: string;
  server_running: boolean;
  gpu_accelerated: boolean;
  selected_model: string;
  vad_installed: boolean;
  models: SttModelInfo[];
  detail: string | null;
}

export interface SttInstallProgress {
  model: string;
  stage: "engine-cpu" | "engine-cuda" | "vad" | "model" | "done" | "error";
  label: string;
  downloaded: number;
  total: number;
  percent: number;
}

// ---- Diagnostic log -------------------------------------------------------

export type LogLevel = "debug" | "info" | "warn" | "error";

export interface LogEntry {
  seq: number;
  /** UTC timestamp, RFC 3339 with milliseconds. */
  ts: string;
  level: LogLevel;
  category: string;
  message: string;
  detail?: string;
}

export interface LogInfo {
  folder: string;
  file: string;
  entries: number;
  write_error: string | null;
}
