import { useEffect, useRef, useState, type ComponentType, type ReactNode } from "react";
import {
  Activity,
  AlertTriangle,
  AppWindow,
  BookMarked,
  Brain,
  Check,
  Cloud,
  Copy,
  Cpu,
  Database,
  Download,
  Eye,
  FileText,
  FolderOpen,
  HardDrive,
  Info,
  Keyboard,
  Loader2,
  Monitor,
  Moon,
  MousePointerClick,
  Pause,
  Play,
  Power,
  RefreshCw,
  Save,
  ScanEye,
  ShieldCheck,
  Smartphone,
  Sparkles,
  Sun,
  Terminal,
  Trash2,
  UserRound,
  Wand2,
  Zap,
} from "lucide-react";
import { useStore } from "@/store";
import { call, errorMessage, on } from "@/lib/api";
import type { OllamaModel, PullDone, PullProgress, SecretStatus, Settings } from "@/lib/types";
import { formatBytes, formatModelSize } from "@/lib/format";
import { ShortcutEditor } from "@/components/ShortcutEditor";
import { IslandSettings } from "@/components/IslandSettings";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Switch } from "@/components/ui/switch";
import { Slider } from "@/components/ui/slider";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { PageHeader } from "@/components/layout/PageHeader";
import DiagnosticsTab from "@/pages/DiagnosticsTab";
import { ActiveModelsCard } from "@/components/ActiveModels";
import { MobileAccessPanel } from "@/components/MobileAccessPanel";

type TabKey = "ai" | "intelligence" | "general" | "privacy" | "mobile" | "island" | "shortcuts" | "diagnostics" | "data";

const MEMORY_LIMITS = [6, 8, 12, 16, 20, 30];

const CONTEXT_SIZES = [2048, 4096, 8192, 16384, 32768, 65536];
const PULL_SUGGESTIONS = ["qwen3-vl:2b", "qwen3:8b", "llama3.2:3b", "gemma3:4b"];
const IN_APP_SHORTCUTS: { keys: string[]; label: string }[] = [
  { keys: ["Ctrl", "N"], label: "New conversation" },
  { keys: ["Ctrl", "K"], label: "Open the command palette" },
  { keys: ["Ctrl", "B"], label: "Show or hide the sidebar" },
  { keys: ["Ctrl", "1"], label: "Go to Home" },
  { keys: ["Ctrl", "2"], label: "Go to Computer" },
  { keys: ["Ctrl", "3"], label: "Go to Memory" },
  { keys: ["Ctrl", "4"], label: "Go to Voice" },
  { keys: ["Ctrl", "5"], label: "Go to Settings" },
  { keys: ["Ctrl", "6"], label: "Go to Plugins" },
  { keys: ["Ctrl", ","], label: "Open Settings" },
  { keys: ["Esc"], label: "Stop the current reply (when not typing)" },
];

function SettingCard({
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

function ToggleRow({
  icon: Icon,
  title,
  description,
  checked,
  onCheckedChange,
  label,
  badge,
}: {
  icon?: ComponentType<{ className?: string }>;
  title: string;
  description: string;
  checked: boolean;
  onCheckedChange: (value: boolean) => void;
  label: string;
  badge?: string;
}) {
  return (
    <div className="flex items-start justify-between gap-4 py-2">
      <div className="flex min-w-0 items-start gap-3">
        {Icon && (
          <span className="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-lg border border-border bg-background/60 text-ember">
            <Icon className="size-3.5" />
          </span>
        )}
        <div className="min-w-0">
          <p className="flex flex-wrap items-center gap-2 text-[12.5px] font-medium text-foreground">
            {title}
            {badge && (
              <span className="rounded-full border border-border px-1.5 py-0 font-mono text-[9.5px] uppercase tracking-[0.05em] text-muted-foreground">
                {badge}
              </span>
            )}
          </p>
          <p className="mt-1 text-[12px] leading-relaxed text-muted-foreground">{description}</p>
        </div>
      </div>
      <Switch checked={checked} onCheckedChange={onCheckedChange} aria-label={label} className="mt-0.5 shrink-0" />
    </div>
  );
}

function Kbd({ children }: { children: ReactNode }) {
  return (
    <kbd className="rounded-md border border-border bg-background/60 px-1.5 py-0.5 font-mono text-[10.5px] text-muted-foreground">
      {children}
    </kbd>
  );
}

async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    try {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand("copy");
      document.body.removeChild(ta);
      return ok;
    } catch {
      return false;
    }
  }
}

export function SettingsPage() {
  const settings = useStore((s) => s.settings);
  const ollama = useStore((s) => s.ollama);
  const loadingOllama = useStore((s) => s.loadingOllama);
  const appInfo = useStore((s) => s.appInfo);
  const stats = useStore((s) => s.stats);

  const refreshOllama = useStore((s) => s.refreshOllama);
  const refreshStats = useStore((s) => s.refreshStats);
  const updateSettings = useStore((s) => s.updateSettings);
  const pushToast = useStore((s) => s.pushToast);
  const clearAllData = useStore((s) => s.clearAllData);

  const [tab, setTab] = useState<TabKey>("ai");
  const [draft, setDraft] = useState<Settings | null>(settings);
  const [testing, setTesting] = useState(false);
  const [pullName, setPullName] = useState("");
  const [pullJob, setPullJob] = useState<{ model: string; status: string; percent: number | null; done: boolean; error: string | null } | null>(null);
  const [deletingModel, setDeletingModel] = useState<OllamaModel | null>(null);
  const [deletingModelBusy, setDeletingModelBusy] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [exporting, setExporting] = useState(false);
  const urlRef = useRef(settings?.ai.ollama_url ?? "");
  urlRef.current = draft?.ai.ollama_url ?? settings?.ai.ollama_url ?? "";
  const [apiKeyStatus, setApiKeyStatus] = useState<SecretStatus | null>(null);
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [apiKeyBusy, setApiKeyBusy] = useState(false);
  const desktopContext = useStore((s) => s.desktopContext);
  const contextLoading = useStore((s) => s.contextLoading);
  const refreshDesktopContext = useStore((s) => s.refreshDesktopContext);
  const observation = useStore((s) => s.observation);
  const observationAt = useStore((s) => s.observationAt);
  const observationPaused = useStore((s) => s.observationPaused);
  const observationBusy = useStore((s) => s.observationBusy);
  const observationError = useStore((s) => s.observationError);
  const observeOn = useStore((s) => s.observeOn);
  const observeActive = useStore((s) => s.observeActive);
  const continuous = useStore((s) => s.continuous);
  const toggleObservationPause = useStore((s) => s.toggleObservationPause);
  const observeNow = useStore((s) => s.observeNow);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    if (tab !== "ai" || draft?.ai.provider !== "openai") return;
    let cancelled = false;
    void call<SecretStatus>("get_ai_key_status")
      .then((s) => {
        if (!cancelled) setApiKeyStatus(s);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [tab, draft?.ai.provider]);

  useEffect(() => {
    void refreshOllama();
    void refreshStats();
  }, [refreshOllama, refreshStats]);

  useEffect(() => {
    let disposed = false;
    let offPull: (() => void) | undefined;
    let offDone: (() => void) | undefined;
    void on<PullProgress>("model:pull", (p) => {
      if (disposed) return;
      setPullJob((job) => (job && job.model === p.model ? { ...job, status: p.status || "Downloading…", percent: p.percent ?? job.percent } : job));
    }).then((un) => {
      if (disposed) un();
      else offPull = un;
    });
    void on<PullDone>("model:pull_done", (p) => {
      if (disposed) return;
      setPullJob((job) => (job && job.model === p.model ? { ...job, done: true, status: p.ok ? "Download complete." : "Download failed.", percent: p.ok ? 100 : job.percent, error: p.ok ? null : (p.error ?? "The model could not be downloaded.") } : job));
      if (p.ok) {
        pushToast(`${p.model} is installed. Click it in the model list to use it for chat.`, "success");
        void refreshOllama(urlRef.current);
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
  }, [pushToast, refreshOllama]);

  if (!settings || !draft) return null;

  const dirty = JSON.stringify(settings) !== JSON.stringify(draft);
  const cloudBlocksObservation = draft.privacy.observe_screen_continuous && draft.ai.provider === "openai" && !draft.ai.cloud_share_context;
  const observationPill = !draft.privacy.allow_screen_capture
    ? { on: false, text: "Off · screen capture is turned off" }
    : cloudBlocksObservation
      ? { on: false, text: "Off · not shared with the cloud provider" }
      : !draft.privacy.observe_screen_continuous
        ? { on: false, text: "Off · Sollstice only looks when asked" }
        : !continuous
          ? { on: true, text: "Ready · starts with continuous conversation" }
          : observationPaused
            ? { on: false, text: "Paused · no automatic observation" }
            : observationBusy
              ? { on: true, text: "Observing · checking the screen…" }
              : { on: true, text: "Observing · updates only when the screen changes" };
  const normalizedDraftUrl = draft.ai.ollama_url.trim().replace(/\/+$/, "");
  const testedUrl = ollama?.url?.replace(/\/+$/, "") ?? "";
  const testIsStale = !!ollama && testedUrl !== normalizedDraftUrl;

  const patchAi = (patch: Partial<Settings["ai"]>) => setDraft((d) => (d ? { ...d, ai: { ...d.ai, ...patch } } : d));
  const patchGeneral = (patch: Partial<Settings["general"]>) =>
    setDraft((d) => (d ? { ...d, general: { ...d.general, ...patch } } : d));
  const patchPrivacy = (patch: Partial<Settings["privacy"]>) =>
    setDraft((d) => (d ? { ...d, privacy: { ...d.privacy, ...patch } } : d));
  const patchMemory = (patch: Partial<Settings["memory"]>) =>
    setDraft((d) => (d ? { ...d, memory: { ...d.memory, ...patch } } : d));
  const patchTools = (patch: Partial<Settings["tools"]>) =>
    setDraft((d) => (d ? { ...d, tools: { ...d.tools, ...patch } } : d));
  const patchMobile = (patch: Partial<Settings["mobile"]>) =>
    setDraft((d) => (d ? { ...d, mobile: { ...d.mobile, ...patch } } : d));

  const saveApiKey = async () => {
    if (!apiKeyDraft.trim() || apiKeyBusy) return;
    setApiKeyBusy(true);
    try {
      const s = await call<SecretStatus>("set_ai_api_key", { key: apiKeyDraft });
      setApiKeyStatus(s);
      setApiKeyDraft("");
      pushToast("Cloud API key saved in Windows Credential Manager.", "success");
    } catch (e) {
      pushToast(errorMessage(e), "error");
    } finally {
      setApiKeyBusy(false);
    }
  };

  const clearApiKey = async () => {
    if (apiKeyBusy) return;
    setApiKeyBusy(true);
    try {
      const s = await call<SecretStatus>("clear_ai_api_key");
      setApiKeyStatus(s);
      pushToast("Cloud API key removed from Windows Credential Manager.", "success");
    } catch (e) {
      pushToast(errorMessage(e), "error");
    } finally {
      setApiKeyBusy(false);
    }
  };

  const saveDraft = async (base?: Settings) => {
    const target = base ?? draft;
    const saved = await updateSettings(target);
    if (saved) {
      pushToast("Settings saved.", "success");
      void refreshOllama(saved.ai.ollama_url);
      return saved;
    }
    return null;
  };

  const discardDraft = () => {
    setDraft(settings);
  };

  const testConnection = async () => {
    setTesting(true);
    const result = await refreshOllama(draft.ai.ollama_url);
    setTesting(false);
    if (result?.connected) {
      pushToast(`Connected to Ollama${result.version ? ` v${result.version}` : ""} · ${result.models.length} ${result.models.length === 1 ? "model" : "models"}.`, "success");
    } else {
      pushToast(result?.error ?? "Could not reach Ollama.", "error");
    }
  };

  const startPull = async (raw?: string) => {
    const model = (raw ?? pullName).trim();
    if (!model) {
      pushToast("Enter a model name, for example qwen3-vl:2b.", "info");
      return;
    }
    if (pullJob && !pullJob.done) {
      pushToast("A model download is already running. Wait for it to finish.", "info");
      return;
    }
    setPullJob({ model, status: "Starting download…", percent: null, done: false, error: null });
    try {
      await call("pull_model", { model });
      setPullName("");
    } catch (e) {
      const msg = errorMessage(e);
      setPullJob({ model, status: "Download failed.", percent: null, done: true, error: msg });
    }
  };

  const models = ollama?.models ?? [];
  const modelOptions = models.map((m) => m.name);
  if (draft.ai.model && !modelOptions.includes(draft.ai.model)) modelOptions.unshift(draft.ai.model);
  const visionOptions = models.filter((m) => m.supports_vision).map((m) => m.name);
  const currentVisionChoice = draft.ai.vision_model || "auto";
  if (currentVisionChoice !== "auto" && !visionOptions.includes(currentVisionChoice)) visionOptions.unshift(currentVisionChoice);
  const contextOptions = CONTEXT_SIZES.includes(draft.ai.num_ctx) ? CONTEXT_SIZES : [draft.ai.num_ctx, ...CONTEXT_SIZES].sort((a, b) => a - b);
  const draftModelInfo = models.find((m) => m.name === draft.ai.model) ?? null;
  const pullRunning = !!pullJob && !pullJob.done;

  const confirmDeleteModel = async () => {
    if (!deletingModel || deletingModelBusy) return;
    const name = deletingModel.name;
    setDeletingModelBusy(true);
    try {
      await call("delete_model", { model: name });
      let nextDraft = draft;
      if (draft.ai.model === name || draft.ai.vision_model === name) {
        nextDraft = {
          ...draft,
          ai: {
            ...draft.ai,
            model: draft.ai.model === name ? "" : draft.ai.model,
            vision_model: draft.ai.vision_model === name ? "" : draft.ai.vision_model,
          },
        };
        setDraft(nextDraft);
      }
      if (settings.ai.model === name || settings.ai.vision_model === name) {
        await saveDraft(nextDraft);
      }
      await refreshOllama(urlRef.current);
      pushToast(`Removed ${name} from Ollama.`, "success");
      setDeletingModel(null);
    } catch (e) {
      pushToast(errorMessage(e), "error");
    } finally {
      setDeletingModelBusy(false);
    }
  };

  const runSetupAgain = async () => {
    await saveDraft({ ...draft, general: { ...draft.general, onboarding_complete: false } });
  };

  const exportData = async () => {
    setExporting(true);
    try {
      const path = await call<string>("export_data_file");
      pushToast(`Export saved to ${path}`, "success");
    } catch (e) {
      pushToast(errorMessage(e), "error");
    } finally {
      setExporting(false);
    }
  };

  const doClearAll = async () => {
    setClearing(true);
    await clearAllData();
    setClearing(false);
    setConfirmClear(false);
  };

  const copyPath = async (text: string, label: string) => {
    const ok = await copyText(text);
    pushToast(ok ? `${label} copied to the clipboard.` : "Could not access the clipboard. Select the path and copy it manually.", ok ? "success" : "info");
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        eyebrow="Settings · Tune Sollstice to your PC"
        title="Settings"
        description="Model connection, privacy, shortcuts and your local data. Settings are stored on this computer only."
        actions={
          <>
            {dirty && (
              <span className="hidden font-mono text-[10.5px] text-warning sm:inline">Unsaved changes</span>
            )}
            <Button type="button" variant="ghost" size="sm" onClick={discardDraft} disabled={!dirty} className="h-8 text-xs">
              Discard
            </Button>
            <Button
              type="button"
              size="sm"
              onClick={() => void saveDraft()}
              disabled={!dirty}
              className="h-8 gap-1.5 bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
            >
              <Save className="size-3.5" /> Save changes
            </Button>
          </>
        }
      />

      <Tabs value={tab} onValueChange={(v) => setTab(v as TabKey)} className="flex min-h-0 flex-1 flex-col">
        <div className="shrink-0 border-b border-border/70 px-8 pt-4">
          <TabsList className="h-9 w-fit justify-start gap-1 bg-transparent p-0">
            {[
              { value: "ai", label: "AI engine", icon: Cpu },
              { value: "intelligence", label: "Intelligence", icon: Brain },
              { value: "general", label: "General", icon: UserRound },
              { value: "privacy", label: "Privacy", icon: ShieldCheck },
              { value: "mobile", label: "Mobile Access", icon: Smartphone },
              { value: "island", label: "Island", icon: AppWindow },
              { value: "shortcuts", label: "Shortcuts", icon: Keyboard },
              { value: "diagnostics", label: "Diagnostics", icon: Activity },
              { value: "data", label: "Data & about", icon: Database },
            ].map((t) => {
              const Icon = t.icon;
              return (
                <TabsTrigger
                  key={t.value}
                  value={t.value}
                  className="h-9 gap-2 rounded-lg border border-transparent px-3 text-[12.5px] text-muted-foreground data-[state=active]:border-border data-[state=active]:bg-card data-[state=active]:text-foreground data-[state=active]:shadow-none"
                >
                  <Icon className="size-3.5" />
                  {t.label}
                </TabsTrigger>
              );
            })}
          </TabsList>
        </div>

        <div className="scrollbar-thin min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto w-full max-w-[980px] space-y-5 px-8 py-6">
            {/* ------------------------------ AI ------------------------------ */}
            <TabsContent value="ai" className="mt-0 space-y-5">
              <ActiveModelsCard className="bg-card" />
              <SettingCard
                icon={Cloud}
                title="AI provider"
                description="Local Ollama runs on this PC and needs no internet. The optional cloud provider sends each request over the internet."
              >
                <div className="grid gap-3 sm:grid-cols-2">
                  <button
                    type="button"
                    onClick={() => patchAi({ provider: "ollama" })}
                    aria-pressed={draft.ai.provider !== "openai"}
                    className={`rounded-xl border p-3.5 text-left transition-colors ${
                      draft.ai.provider !== "openai"
                        ? "border-ember/50 bg-ember/8"
                        : "border-border bg-background/40 hover:border-border/80"
                    }`}
                  >
                    <span className="flex items-center justify-between gap-2">
                      <span className="text-[13px] font-medium text-foreground">Local Ollama</span>
                      <span className="rounded-full border border-success/40 bg-success/10 px-2 py-0.5 font-mono text-[9.5px] uppercase tracking-[0.06em] text-success">
                        This PC · no internet
                      </span>
                    </span>
                    <span className="mt-1.5 block text-[12px] leading-relaxed text-muted-foreground">
                      Chat, tool calling, screenshots, memories and desktop context stay on this computer.
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => patchAi({ provider: "openai" })}
                    aria-pressed={draft.ai.provider === "openai"}
                    className={`rounded-xl border p-3.5 text-left transition-colors ${
                      draft.ai.provider === "openai"
                        ? "border-warning/60 bg-warning/8"
                        : "border-border bg-background/40 hover:border-border/80"
                    }`}
                  >
                    <span className="flex items-center justify-between gap-2">
                      <span className="text-[13px] font-medium text-foreground">Cloud provider (OpenAI-compatible)</span>
                      <span className="rounded-full border border-warning/40 bg-warning/10 px-2 py-0.5 font-mono text-[9.5px] uppercase tracking-[0.06em] text-warning">
                        Internet · optional
                      </span>
                    </span>
                    <span className="mt-1.5 block text-[12px] leading-relaxed text-muted-foreground">
                      Sends chat text (and only what you allow below) to a provider you choose. Screenshots are never sent.
                    </span>
                  </button>
                </div>

                {draft.ai.provider === "openai" && (
                  <div className="mt-5 space-y-4 rounded-xl border border-warning/35 bg-background/40 p-4">
                    <p className="flex items-start gap-2 text-[12px] leading-relaxed text-muted-foreground">
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                      <span>
                        <span className="text-foreground">Requests leave this PC.</span> Your message, the conversation history
                        and tool results go to this provider over the internet. Screenshots and images are only processed
                        locally, so switch back to Local Ollama for screen analysis. Memories and desktop context are sent
                        only when you turn on the sharing switches below.
                      </span>
                    </p>
                    <div className="grid gap-4 sm:grid-cols-2">
                      <div>
                        <label htmlFor="set-cloud-url" className="label-mono mb-1.5 block text-[10px]">
                          Base URL
                        </label>
                        <Input
                          id="set-cloud-url"
                          value={draft.ai.cloud_base_url}
                          onChange={(e) => patchAi({ cloud_base_url: e.target.value })}
                          placeholder="https://api.openai.com/v1"
                          spellCheck={false}
                          className="h-10 font-mono text-[12.5px]"
                        />
                      </div>
                      <div>
                        <label htmlFor="set-cloud-model" className="label-mono mb-1.5 block text-[10px]">
                          Cloud model
                        </label>
                        <Input
                          id="set-cloud-model"
                          value={draft.ai.cloud_model}
                          onChange={(e) => patchAi({ cloud_model: e.target.value })}
                          placeholder="For example gpt-4.1-mini"
                          spellCheck={false}
                          className="h-10 font-mono text-[12.5px]"
                        />
                      </div>
                    </div>
                    <div>
                      <label htmlFor="set-cloud-key" className="label-mono mb-1.5 block text-[10px]">
                        API key · stored in Windows Credential Manager
                      </label>
                      {apiKeyStatus?.configured ? (
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="inline-flex items-center gap-1.5 rounded-lg border border-success/35 bg-success/8 px-2.5 py-1.5 text-[12px] text-success">
                            <Check className="size-3.5" /> Key saved {apiKeyStatus.hint ? `(${apiKeyStatus.hint})` : ""}
                          </span>
                          <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={() => void clearApiKey()}
                            disabled={apiKeyBusy}
                            className="h-8 text-xs"
                          >
                            Remove key
                          </Button>
                        </div>
                      ) : (
                        <div className="flex flex-wrap gap-2">
                          <Input
                            id="set-cloud-key"
                            type="password"
                            value={apiKeyDraft}
                            onChange={(e) => setApiKeyDraft(e.target.value)}
                            placeholder="Paste the provider API key"
                            autoComplete="off"
                            spellCheck={false}
                            className="h-9 min-w-[220px] flex-1 font-mono text-[12.5px]"
                          />
                          <Button
                            type="button"
                            size="sm"
                            onClick={() => void saveApiKey()}
                            disabled={apiKeyBusy || !apiKeyDraft.trim()}
                            className="h-9 gap-1.5 text-xs"
                          >
                            {apiKeyBusy ? <Loader2 className="size-3.5 animate-spin" /> : <Save className="size-3.5" />}
                            Save key
                          </Button>
                        </div>
                      )}
                      <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                        The key is kept outside settings.json, is never exported, and is never shown again in full. It is only
                        used when the cloud provider is selected.
                      </p>
                    </div>
                    <div className="space-y-2.5 border-t border-border/70 pt-3">
                      <ToggleRow
                        title="Share saved memories with the cloud provider"
                        label="Share saved memories"
                        description="Off by default. When off, long-term memories stay on this PC, are not sent with requests, and the memory tools are withheld from the cloud model."
                        checked={draft.ai.cloud_share_memory}
                        onCheckedChange={(v) => patchAi({ cloud_share_memory: v })}
                      />
                      <ToggleRow
                        title="Share desktop context with the cloud provider"
                        label="Share desktop context"
                        description="Off by default. When off, the active app, window title and open windows are not sent and the context tools are withheld. Interface elements are never sent unless you also enable them in Intelligence and this switch."
                        checked={draft.ai.cloud_share_context}
                        onCheckedChange={(v) => patchAi({ cloud_share_context: v })}
                      />
                    </div>
                  </div>
                )}
              </SettingCard>

              <SettingCard
                icon={Cloud}
                title="Ollama connection"
                description="Sollstice talks to Ollama directly over HTTP on this machine. Nothing passes through a Sollstice server."
                actions={
                  <Button type="button" variant="outline" size="sm" onClick={() => void testConnection()} disabled={testing} className="h-8 shrink-0 gap-1.5 text-xs">
                    {testing || loadingOllama ? <Loader2 className="size-3.5 animate-spin" /> : <RefreshCw className="size-3.5" />}
                    Test connection
                  </Button>
                }
              >
                <label htmlFor="set-ollama-url" className="label-mono mb-1.5 block text-[10px]">
                  Ollama address
                </label>
                <Input
                  id="set-ollama-url"
                  value={draft.ai.ollama_url}
                  onChange={(e) => patchAi({ ollama_url: e.target.value })}
                  placeholder="http://127.0.0.1:11434"
                  spellCheck={false}
                  className="h-10 font-mono text-[12.5px]"
                />
                <div className="mt-2.5 text-[12px] leading-relaxed">
                  {ollama?.connected ? (
                    <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-success">
                      <Check className="size-3.5 shrink-0" />
                      Connected to Ollama {ollama.version ? `v${ollama.version}` : ""} · {models.length} {models.length === 1 ? "model" : "models"} installed
                      {testIsStale && <span className="text-warning">· results are for {testedUrl}; press Test connection for the new address</span>}
                    </p>
                  ) : (
                    <p className="flex items-start gap-2 text-muted-foreground">
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                      <span>
                        {ollama?.error ?? "Not checked yet."} Make sure Ollama is running (<span className="font-mono text-foreground">ollama serve</span>) and the address is right.
                      </span>
                    </p>
                  )}
                  {!/^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(?::\d+)?/i.test(normalizedDraftUrl) && normalizedDraftUrl.length > 0 && (
                    <p className="mt-1.5 flex items-start gap-2 text-warning">
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                      This is not a localhost address. Prompts, screenshots and tool results will be sent to that server.
                    </p>
                  )}
                </div>
              </SettingCard>

              <SettingCard
                icon={HardDrive}
                title="Installed models"
                description="Click a model to use it for chat. Vision models can see screenshots; tools models can operate the desktop and files."
              >
                {models.length === 0 ? (
                  <div className="rounded-xl border border-dashed border-border px-4 py-6 text-center text-[12.5px] leading-relaxed text-muted-foreground">
                    {ollama?.connected
                      ? "No models are installed in Ollama yet. Download one below, or run `ollama pull qwen3-vl:2b` in a terminal."
                      : "Connect to Ollama to see installed models."}
                  </div>
                ) : (
                  <ul className="space-y-1.5">
                    {models.map((m) => {
                      const active = draft.ai.model === m.name;
                      const isVisionHelper = draft.ai.vision_model === m.name;
                      const deleting = deletingModel?.name === m.name && deletingModelBusy;
                      return (
                        <li
                          key={m.name}
                          className={cn(
                            "flex items-center gap-3 rounded-xl border px-3 py-2.5 transition-colors",
                            active ? "border-ember/45 bg-ember/[0.06]" : "border-border/80 bg-background/30 hover:border-border hover:bg-background/60",
                          )}
                        >
                          <button
                            type="button"
                            onClick={() => {
                              let vision = draft.ai.vision_model;
                              if (m.supports_vision && !vision) vision = m.name;
                              if (!m.supports_vision && !vision) {
                                const v = models.find((x) => x.supports_vision);
                                if (v) vision = v.name;
                              }
                              patchAi({ model: m.name, vision_model: vision });
                            }}
                            aria-pressed={active}
                            className="flex min-w-0 flex-1 items-center gap-3 text-left outline-none focus-visible:ring-2 focus-visible:ring-ring"
                          >
                            <span
                              className={cn(
                                "flex size-4 shrink-0 items-center justify-center rounded-full border",
                                active ? "border-ember bg-ember text-[#1c1209]" : "border-input",
                              )}
                            >
                              {active && <Check className="size-2.5" strokeWidth={3} />}
                            </span>
                            <span className="min-w-0 flex-1">
                              <span className="flex flex-wrap items-center gap-1.5">
                                <span className="truncate font-mono text-[12.5px] text-foreground" title={m.name}>
                                  {m.name}
                                </span>
                                {active && (
                                  <span className="rounded-md border border-ember/30 bg-ember/10 px-1.5 py-0.5 font-mono text-[9.5px] uppercase tracking-wide text-ember">
                                    Chat
                                  </span>
                                )}
                                {isVisionHelper && (
                                  <span className="rounded-md border border-info/30 bg-info/10 px-1.5 py-0.5 font-mono text-[9.5px] uppercase tracking-wide text-info">
                                    Vision helper
                                  </span>
                                )}
                              </span>
                              <span className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 font-mono text-[10px] text-muted-foreground">
                                <span>{formatModelSize(m.size)}</span>
                                {m.parameter_size && <span>· {m.parameter_size}</span>}
                                {m.quantization && <span>· {m.quantization}</span>}
                                {m.supports_vision && <span className="rounded border border-ember/30 px-1 text-ember">vision</span>}
                                {m.supports_tools && <span className="rounded border border-border px-1">tools</span>}
                                {!m.supports_vision && !m.supports_tools && <span className="rounded border border-border px-1">chat only</span>}
                              </span>
                            </span>
                          </button>
                          <button
                            type="button"
                            onClick={() => setDeletingModel(m)}
                            disabled={pullRunning || deletingModelBusy}
                            aria-label={`Delete ${m.name}`}
                            title="Delete this model from disk"
                            className="flex size-8 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-accent hover:text-destructive disabled:opacity-40"
                          >
                            {deleting ? <Loader2 className="size-3.5 animate-spin" /> : <Trash2 className="size-3.5" />}
                          </button>
                        </li>
                      );
                    })}
                  </ul>
                )}

                <div className="mt-4 rounded-xl border border-border/80 bg-background/40 p-3.5">
                  <p className="label-mono mb-2 text-[10px]">Download a model from Ollama</p>
                  <div className="flex flex-wrap gap-2">
                    <Input
                      value={pullName}
                      onChange={(e) => setPullName(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && !pullRunning) {
                          e.preventDefault();
                          void startPull();
                        }
                      }}
                      placeholder="qwen3-vl:2b"
                      aria-label="Model name to download"
                      disabled={pullRunning || !ollama?.connected}
                      className="h-9 min-w-[200px] flex-1 font-mono text-xs"
                    />
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      onClick={() => void startPull()}
                      disabled={pullRunning || !pullName.trim() || !ollama?.connected}
                      className="h-9 gap-1.5 text-xs"
                    >
                      {pullRunning ? <Loader2 className="size-3.5 animate-spin" /> : <Download className="size-3.5" />}
                      {pullRunning ? "Downloading…" : "Download model"}
                    </Button>
                  </div>
                  <div className="mt-2 flex flex-wrap items-center gap-1.5">
                    <span className="text-[11px] text-muted-foreground">Quick picks:</span>
                    {PULL_SUGGESTIONS.map((name) => (
                      <button
                        key={name}
                        type="button"
                        disabled={pullRunning || !ollama?.connected}
                        onClick={() => void startPull(name)}
                        className="rounded-md border border-border px-2 py-0.5 font-mono text-[10.5px] text-muted-foreground transition-colors hover:border-ember/40 hover:text-foreground disabled:opacity-45"
                      >
                        {name}
                      </button>
                    ))}
                  </div>
                  {pullJob && (
                    <div className="mt-3">
                      <div className="mb-1.5 flex items-center justify-between gap-3 font-mono text-[10.5px]">
                        <span className="truncate text-muted-foreground">
                          {pullJob.model} · {pullJob.status}
                          {pullJob.percent !== null && !pullJob.done ? ` · ${pullJob.percent.toFixed(0)}%` : ""}
                        </span>
                        {pullJob.done && !pullJob.error && <Check className="size-3.5 shrink-0 text-success" />}
                      </div>
                      {!pullJob.error && (
                        <div className="h-1.5 overflow-hidden rounded-full bg-secondary">
                          <div
                            className={cn("h-full rounded-full bg-ember transition-[width] duration-300", pullJob.percent === null && "w-1/4 animate-sollstice-pulse")}
                            style={pullJob.percent !== null ? { width: `${Math.min(100, Math.max(0, pullJob.percent))}%` } : undefined}
                          />
                        </div>
                      )}
                      {pullJob.error && <p className="text-[12px] leading-relaxed text-destructive">{pullJob.error}</p>}
                    </div>
                  )}
                  <p className="mt-2 text-[11px] leading-relaxed text-muted-foreground">
                    Models download from Ollama's library over the internet and are stored by Ollama on this PC. <span className="font-mono text-foreground">qwen3-vl:2b</span> (vision + tools, about 2 GB) is a good small start.
                  </p>
                </div>
              </SettingCard>

              <SettingCard
                icon={Sparkles}
                title="Chat behaviour"
                description="Defaults for every new reply. Changes apply when you press Save changes."
              >
                <div className="grid gap-4 sm:grid-cols-2">
                  <div>
                    <label className="label-mono mb-1.5 block text-[10px]">Chat model</label>
                    <Select value={draft.ai.model || undefined} onValueChange={(v) => patchAi({ model: v })}>
                      <SelectTrigger className="h-10 w-full font-mono text-xs" aria-label="Chat model">
                        <SelectValue placeholder="Choose a model" />
                      </SelectTrigger>
                      <SelectContent>
                        {modelOptions.length === 0 && <SelectItem value="__none" disabled>No models installed</SelectItem>}
                        {modelOptions.map((name) => (
                          <SelectItem key={name} value={name} className="font-mono text-xs">
                            {name}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                    <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                      {draftModelInfo
                        ? draftModelInfo.supports_tools
                          ? "Supports tool calling and desktop actions."
                          : "Chat only — no tool calling. Pick a tools-capable model for desktop tasks."
                        : "Select an installed model."}
                    </p>
                  </div>
                  <div>
                    <label className="label-mono mb-1.5 block text-[10px]">Vision helper for screenshots</label>
                    <Select
                      value={draft.ai.vision_model && (visionOptions.includes(draft.ai.vision_model) || draft.ai.vision_model) ? draft.ai.vision_model : "auto"}
                      onValueChange={(v) => patchAi({ vision_model: v === "auto" ? "" : v })}
                    >
                      <SelectTrigger className="h-10 w-full font-mono text-xs" aria-label="Vision model">
                        <SelectValue placeholder="Auto" />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="auto">Auto — use the chat model if it can see</SelectItem>
                        {visionOptions.map((name) => (
                          <SelectItem key={name} value={name} className="font-mono text-xs">
                            {name}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                    <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                      {draftModelInfo?.supports_vision
                        ? "The chat model sees screenshots itself."
                        : draft.ai.vision_model
                          ? "Text-only chat model: this model describes screenshots first."
                          : "Text-only chat model and no helper. Screen questions will ask you to set one."}
                    </p>
                  </div>
                </div>

                <div className="mt-5 grid gap-5 sm:grid-cols-2">
                  <div>
                    <div className="mb-2 flex items-center justify-between">
                      <label className="label-mono text-[10px]">Creativity (temperature)</label>
                      <span className="font-mono text-[11px] text-muted-foreground">{draft.ai.temperature.toFixed(2)}</span>
                    </div>
                    <Slider
                      value={[draft.ai.temperature]}
                      min={0}
                      max={1.5}
                      step={0.05}
                      onValueChange={(v) => patchAi({ temperature: v[0] ?? 0.6 })}
                      aria-label="Temperature"
                    />
                    <p className="mt-2 text-[11px] leading-relaxed text-muted-foreground">Lower is more focused and consistent; higher is more varied. 0.6 is a good default.</p>
                  </div>
                  <div className="grid grid-cols-2 gap-3">
                    <div>
                      <label className="label-mono mb-1.5 block text-[10px]">Context size</label>
                      <Select value={String(draft.ai.num_ctx)} onValueChange={(v) => patchAi({ num_ctx: Number(v) })}>
                        <SelectTrigger className="h-9 w-full font-mono text-xs" aria-label="Context size">
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          {contextOptions.map((n) => (
                            <SelectItem key={n} value={String(n)} className="font-mono text-xs">
                              {n.toLocaleString()} tokens
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                    </div>
                    <div>
                      <label htmlFor="set-steps" className="label-mono mb-1.5 block text-[10px]">Max agent steps</label>
                      <Input
                        id="set-steps"
                        type="number"
                        min={1}
                        max={20}
                        value={draft.ai.max_steps}
                        onChange={(e) => patchAi({ max_steps: Math.max(1, Math.min(20, Number(e.target.value) || 1)) })}
                        className="h-9 font-mono text-xs"
                      />
                    </div>
                  </div>
                </div>

                <div className="mt-4 grid gap-2.5 sm:grid-cols-2">
                  <div className="flex items-center justify-between gap-4 rounded-xl border border-border/80 bg-background/30 px-3.5 py-3">
                    <div>
                      <p className="text-[12.5px] font-medium">Stream replies</p>
                      <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">Show words as the model writes them. Turn off to wait for the full answer.</p>
                    </div>
                    <Switch checked={draft.ai.stream} onCheckedChange={(v) => patchAi({ stream: v })} aria-label="Stream replies" />
                  </div>
                  <div className="flex items-center justify-between gap-4 rounded-xl border border-border/80 bg-background/30 px-3.5 py-3">
                    <div>
                      <p className="text-[12.5px] font-medium">Tool calling</p>
                      <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">Allow the model to request desktop, file and memory tools. Turning this off also hides the Tools switch in chat.</p>
                    </div>
                    <Switch checked={draft.ai.tool_calling} onCheckedChange={(v) => patchAi({ tool_calling: v })} aria-label="Tool calling" />
                  </div>
                </div>

                <div className="mt-5">
                  <label htmlFor="set-system" className="label-mono mb-1.5 block text-[10px]">
                    Custom instructions
                  </label>
                  <Textarea
                    id="set-system"
                    value={draft.ai.system_prompt}
                    onChange={(e) => patchAi({ system_prompt: e.target.value })}
                    placeholder="For example: Answer in British English. Keep code examples short. Always ask before suggesting a new library."
                    rows={4}
                    maxLength={4000}
                    className="min-h-[96px] resize-y bg-background/50 text-[13px] leading-relaxed"
                  />
                  <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                    Added to the end of Sollstice's built-in instructions. Sollstice's safety rules, memory context and approval behaviour
                    cannot be overridden here.
                  </p>
                </div>
              </SettingCard>

              <SettingCard
                icon={Wand2}
                title="Background utility model"
                description="A small local model that does quiet background jobs such as extracting long-term memories after a reply. Using a small model here keeps your main chat model free and saves memory. On a single GPU, a different utility model can make Ollama swap the chat model out between messages."
              >
                <label htmlFor="set-utility-model" className="label-mono mb-1.5 block text-[10px]">
                  Utility model (Ollama, local)
                </label>
                <Select
                  value={draft.ai.utility_model || "chat"}
                  onValueChange={(v) => patchAi({ utility_model: v === "chat" ? "" : v })}
                >
                  <SelectTrigger id="set-utility-model" className="h-10 text-[12.5px]">
                    <SelectValue placeholder="Choose a utility model" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="chat">Use the chat model{draft.ai.model ? ` (${draft.ai.model})` : ""}</SelectItem>
                    {models.map((m) => (
                      <SelectItem key={m.name} value={m.name}>
                        {m.name}
                      </SelectItem>
                    ))}
                    {draft.ai.utility_model && !models.some((m) => m.name === draft.ai.utility_model) && (
                      <SelectItem value={draft.ai.utility_model}>{draft.ai.utility_model} (not installed)</SelectItem>
                    )}
                  </SelectContent>
                </Select>
                <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                  Leave this on the chat model if you only have one model. Automatic extraction runs only with the local Ollama
                  provider; it never runs when the cloud provider is selected. Vision and chat models are chosen above.
                </p>
              </SettingCard>
            </TabsContent>

            {/* ------------------------------ Intelligence ------------------------------ */}
            <TabsContent value="intelligence" className="mt-0 space-y-5">
              <SettingCard
                icon={ScanEye}
                title="Desktop context"
                description="Sollstice can read what you are working in so answers fit the app in front of you. Collection is read-only, happens only when a message is sent or when you ask here, and is never done in the background."
              >
                <div className="space-y-1">
                  <ToggleRow
                    icon={ScanEye}
                    title="Understand my desktop context"
                    label="Desktop context"
                    badge="Local"
                    description="Adds the active application and active window title to each request. Off means Sollstice only knows what you type or attach."
                    checked={draft.ai.context_enabled}
                    onCheckedChange={(v) => patchAi({ context_enabled: v })}
                  />
                  <ToggleRow
                    icon={AppWindow}
                    title="List open applications"
                    label="Open applications"
                    description="Includes the names and titles of visible windows in the context. Window titles can reveal document or page names."
                    checked={draft.ai.context_include_apps}
                    onCheckedChange={(v) => patchAi({ context_include_apps: v })}
                  />
                  <ToggleRow
                    icon={MousePointerClick}
                    title="Read visible interface elements"
                    label="Interface elements"
                    description="Uses Windows UI Automation (read-only, on demand, cached for 3 seconds) to list the controls in the foreground window, such as buttons, tabs and text fields. Slower, so off by default."
                    checked={draft.ai.context_include_elements}
                    onCheckedChange={(v) => patchAi({ context_include_elements: v })}
                  />
                </div>
                <div className="mt-4 rounded-xl border border-border/70 bg-background/40 p-3.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <p className="label-mono text-[10px] text-muted-foreground">Live preview · collected now, read-only</p>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => void refreshDesktopContext(true)}
                      disabled={contextLoading || !draft.ai.context_enabled}
                      className="h-8 gap-1.5 text-xs"
                    >
                      {contextLoading ? <Loader2 className="size-3.5 animate-spin" /> : <RefreshCw className="size-3.5" />}
                      Preview context
                    </Button>
                  </div>
                  {!draft.ai.context_enabled ? (
                    <p className="mt-2 text-[12px] text-muted-foreground">Context awareness is turned off.</p>
                  ) : desktopContext ? (
                    <div className="mt-2.5 space-y-2 text-[12px] leading-relaxed text-muted-foreground">
                      <p>
                        <span className="text-foreground">Active:</span> {desktopContext.active_app || "unknown"}
                        {desktopContext.active_title ? ` — ${desktopContext.active_title}` : ""}
                      </p>
                      {desktopContext.open_windows.length > 0 && (
                        <p>
                          <span className="text-foreground">Open windows ({desktopContext.open_windows.length}):</span>{" "}
                          {desktopContext.open_windows
                            .slice(0, 8)
                            .map((w) => `${w.app} — ${w.title}`)
                            .join("; ")}
                          {desktopContext.open_windows.length > 8 ? ` … and ${desktopContext.open_windows.length - 8} more` : ""}
                        </p>
                      )}
                      <p>
                        <span className="text-foreground">Visible elements:</span>{" "}
                        {desktopContext.elements.length > 0
                          ? desktopContext.elements
                              .slice(0, 10)
                              .map((e) => `${e.role} “${e.name || "(no name)"}”`)
                              .join(", ")
                          : (desktopContext.elements_note ??
                            "none (reading interface elements is off, or saved changes are not applied yet)")}
                      </p>
                      <p className="font-mono text-[10.5px] text-muted-foreground/75">
                        Local only. Cloud providers receive this context only if you enable ‘Share desktop context’ in AI engine.
                      </p>
                    </div>
                  ) : (
                    <p className="mt-2 text-[12px] text-muted-foreground">
                      Press Preview context to see exactly what Sollstice reads on this PC. Save changes first if you just changed
                      these switches.
                    </p>
                  )}
                </div>
              </SettingCard>

              <SettingCard
                icon={Brain}
                title="Long-term memory"
                description="Sollstice keeps durable facts, preferences, projects and instructions you state, and recalls the most relevant ones. Conversations are never saved wholesale."
              >
                <div className="space-y-1">
                  <ToggleRow
                    icon={Brain}
                    title="Long-term memory"
                    label="Long-term memory"
                    badge="Local"
                    description="Master switch. When off, Sollstice neither recalls nor saves memories, and the remember tools are disabled."
                    checked={draft.memory.enabled}
                    onCheckedChange={(v) => patchMemory({ enabled: v })}
                  />
                  <ToggleRow
                    icon={Sparkles}
                    title="Automatic memory extraction"
                    label="Automatic extraction"
                    description="After a normal reply, a local model extracts at most three durable facts the user stated. Questions, small talk, secrets and duplicates are filtered out."
                    checked={draft.memory.auto_extract}
                    onCheckedChange={(v) => patchMemory({ auto_extract: v })}
                  />
                  <ToggleRow
                    icon={Monitor}
                    title="Remember frequently used applications"
                    label="App usage counts"
                    description="Counts which applications are in front when you send a message (process names only, never window titles) so Sollstice can mention your usual apps. Stored locally."
                    checked={draft.memory.track_app_usage}
                    onCheckedChange={(v) => patchMemory({ track_app_usage: v })}
                  />
                </div>
                <div className="mt-4 max-w-xs">
                  <label htmlFor="set-memory-limit" className="label-mono mb-1.5 block text-[10px]">
                    Memories added to each request
                  </label>
                  <Select
                    value={String(draft.memory.max_injected)}
                    onValueChange={(v) => patchMemory({ max_injected: Number(v) || 12 })}
                  >
                    <SelectTrigger id="set-memory-limit" className="h-10 text-[12.5px]">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {[...new Set([...MEMORY_LIMITS, draft.memory.max_injected])]
                        .sort((a, b) => a - b)
                        .map((n) => (
                          <SelectItem key={n} value={String(n)}>
                            Up to {n} memories
                          </SelectItem>
                        ))}
                    </SelectContent>
                  </Select>
                  <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                    Ranked by relevance: word overlap with your request, category, pinned memories and recency. Edit or delete
                    anything on the Memory page.
                  </p>
                </div>
              </SettingCard>

              <SettingCard
                icon={Terminal}
                title="Tools & permissions"
                description="Every tool has a defined permission level. Some always ask for approval; two powerful ones are off until you enable them, and still always ask."
              >
                <div className="space-y-3 rounded-xl border border-border/70 bg-background/40 p-3.5 text-[12px] leading-relaxed text-muted-foreground">
                  <p>
                    <span className="text-foreground">Always asks, even if other confirmations are off:</span> clipboard read and
                    write, window changes, permanent deletion, terminal commands and code execution. Each approval shows the
                    exact text, command, path or snippet.
                  </p>
                  <p>
                    <span className="text-foreground">Asks according to Privacy settings:</span> clicks, scrolling, dragging, UI-control
                    actions, typing and key presses, launching apps and opening links, reading, writing and creating files. Auto-Allow
                    Permissions (Privacy) can approve routine home-folder reads, folder creation, registered app launches and http(s)
                    links without a dialog; it never covers writes, deletion, clicks, scrolling, dragging, UI controls, typing, key
                    presses, clipboard, window changes, terminal, code, unknown programs or plugin and MCP tools.
                  </p>
                  <p>
                    <span className="text-foreground">Never asks:</span> read-only context, the agent's screenshot tool, open-window
                    list, folder listing, file and app search, pointer moves, system information, memory and task plans. File tools only
                    work inside your home folder, and credential stores, browser profiles and Sollstice's own data are always blocked.
                  </p>
                </div>
                <div className="mt-3 space-y-1">
                  <ToggleRow
                    icon={Terminal}
                    title="Terminal commands"
                    label="Terminal commands"
                    badge="Off by default · always asks"
                    description="Lets the model request a cmd.exe /C command in your home folder (25 s limit). Every command is shown to you in full before it runs. Commands run with your user rights."
                    checked={draft.tools.terminal_enabled}
                    onCheckedChange={(v) => patchTools({ terminal_enabled: v })}
                  />
                  <ToggleRow
                    icon={Terminal}
                    title="Code execution"
                    label="Code execution"
                    badge="Off by default · always asks"
                    description="Lets the model run a short PowerShell, Python or JavaScript snippet (25 s limit, 20 KB limit) after you approve the exact code. The snippet runs with your user rights."
                    checked={draft.tools.code_execution_enabled}
                    onCheckedChange={(v) => patchTools({ code_execution_enabled: v })}
                  />
                </div>
                <p className="mt-3 text-[11px] leading-relaxed text-muted-foreground">
                  Custom instructions live in the AI engine tab. A running task can always be stopped from the Dynamic Island.
                </p>
              </SettingCard>
            </TabsContent>

            {/* ------------------------------ Diagnostics ------------------------------ */}
            {/* --------------------------- Mobile Access --------------------------- */}
            <TabsContent value="mobile" className="mt-0 space-y-5">
              <MobileAccessPanel
                mobile={draft.mobile}
                savedMobile={settings.mobile}
                patchMobile={patchMobile}
                onSave={async () => (await saveDraft()) !== null}
                pushToast={pushToast}
              />
            </TabsContent>

            <TabsContent value="diagnostics" className="mt-0 space-y-5">
              <DiagnosticsTab />
            </TabsContent>

            {/* ------------------------------ General ------------------------------ */}
            <TabsContent value="general" className="mt-0 space-y-5">
              <SettingCard icon={UserRound} title="Profile & appearance" description="How Sollstice addresses you and how the interface looks.">
                <div className="grid gap-5 sm:grid-cols-2">
                  <div>
                    <label htmlFor="set-name" className="label-mono mb-1.5 block text-[10px]">
                      What should Sollstice call you?
                    </label>
                    <Input
                      id="set-name"
                      value={draft.general.display_name}
                      onChange={(e) => patchGeneral({ display_name: e.target.value })}
                      placeholder="Your first name (optional)"
                      maxLength={40}
                      className="h-10"
                    />
                    <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">Used in greetings and the assistant's system prompt. Leave empty to skip it.</p>
                  </div>
                  <div>
                    <span className="label-mono mb-1.5 block text-[10px]">Theme</span>
                    <div className="grid grid-cols-3 gap-2" role="group" aria-label="Theme">
                      {[
                        { value: "dark", label: "Dark", icon: Moon },
                        { value: "light", label: "Light", icon: Sun },
                        { value: "system", label: "System", icon: Monitor },
                      ].map((opt) => {
                        const Icon = opt.icon;
                        const active = draft.general.theme === opt.value;
                        return (
                          <button
                            key={opt.value}
                            type="button"
                            aria-pressed={active}
                            onClick={() => patchGeneral({ theme: opt.value as Settings["general"]["theme"] })}
                            className={cn(
                              "flex h-[72px] flex-col items-center justify-center gap-2 rounded-xl border text-xs font-medium transition-colors",
                              active ? "border-ember/50 bg-ember/[0.07] text-foreground" : "border-border/80 bg-background/30 text-muted-foreground hover:border-border hover:text-foreground",
                            )}
                          >
                            <Icon className={cn("size-4", active && "text-ember")} />
                            {opt.label}
                          </button>
                        );
                      })}
                    </div>
                    <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">Dark is Sollstice's default. System follows your Windows app theme.</p>
                  </div>
                </div>
              </SettingCard>

              <SettingCard icon={Wand2} title="Setup walkthrough" description="Run the first-run setup again to change your model, privacy choices and voice preferences step by step.">
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border/80 bg-background/30 px-3.5 py-3">
                  <div className="min-w-0">
                    <p className="text-[12.5px] font-medium">First-run setup</p>
                    <p className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
                      Opens the welcome walkthrough. Your conversations, memories and settings are kept; choices you confirm replace the matching settings. Unsaved edits on this page are saved first.
                    </p>
                  </div>
                  <Button type="button" variant="outline" size="sm" onClick={() => void runSetupAgain()} className="h-8 shrink-0 gap-1.5 text-xs">
                    <Wand2 className="size-3.5" /> Run setup again
                  </Button>
                </div>
              </SettingCard>

              <SettingCard icon={Power} title="Background operation" description="After setup, Sollstice lives in the Dynamic Island and the tray icon. Closing the main window hides it instead of quitting.">
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border/80 bg-background/30 px-3.5 py-3">
                  <div className="min-w-0">
                    <p className="text-[12.5px] font-medium">Quit Sollstice completely</p>
                    <p className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
                      Stops the voice helper, releases the keyboard hook and removes the island from the screen. Use “Show Sollstice Island” or “Open Sollstice” in the tray menu to bring it back instead of quitting.
                    </p>
                  </div>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => void call("quit_app").catch((e) => pushToast(errorMessage(e), "error"))}
                    className="h-8 shrink-0 gap-1.5 text-xs"
                  >
                    <Power className="size-3.5" /> Quit Sollstice
                  </Button>
                </div>
              </SettingCard>
            </TabsContent>

            {/* ------------------------------ Privacy ------------------------------ */}
            <TabsContent value="privacy" className="mt-0 space-y-5">
              <SettingCard
                icon={ScanEye}
                title="Screen & screenshots"
                description="Outside continuous screen observation (below), screen capture is always an explicit action: you press Capture, Analyse or send with Use screen on, or the agent asks to look."
              >
                <div>
                  <ToggleRow
                    icon={ScanEye}
                    title="Allow screen capture"
                    description="Master switch. When off, chat's Use screen, the Computer page, screen observation and the agent's screenshot tool all refuse to capture."
                    checked={draft.privacy.allow_screen_capture}
                    onCheckedChange={(v) => patchPrivacy({ allow_screen_capture: v })}
                    label="Allow screen capture"
                  />
                  <ToggleRow
                    icon={Eye}
                    title="Leave Sollstice out of the screenshot"
                    description="If Sollstice is the focused window, it is left out of the screenshot so the app behind it is in the picture. Screen observation and the agent's screenshot tool also leave the island out while you work in another app. On current Windows versions Sollstice stays on screen while this happens."
                    checked={draft.privacy.hide_window_on_capture}
                    onCheckedChange={(v) => patchPrivacy({ hide_window_on_capture: v })}
                    label="Leave Sollstice out of the screenshot"
                  />
                  <ToggleRow
                    icon={HardDrive}
                    title="Save screenshots in chat history"
                    description="When off, screenshot pixels are discarded after the reply and only a small marker is kept. When on, the PNG is stored in your local database."
                    checked={draft.privacy.save_screenshots}
                    onCheckedChange={(v) => patchPrivacy({ save_screenshots: v })}
                    label="Save screenshots in chat history"
                    badge={draft.privacy.save_screenshots ? "Stores pixels" : undefined}
                  />
                </div>
              </SettingCard>

              <SettingCard
                icon={ScanEye}
                title="Screen Observation"
                description="Let Sollstice watch the screen while continuous conversation is on, so it knows what you are looking at without being told. Everything here is local and stops as soon as continuous mode ends."
              >
                <div>
                  <ToggleRow
                    icon={Eye}
                    title="Observe Screen in Continuous Mode"
                    description="While continuous conversation is on, check the screen every few seconds and use what is visible as context. When off, Sollstice only looks when you ask (Use screen, Analyse or the agent's screenshot tool)."
                    checked={draft.privacy.observe_screen_continuous}
                    onCheckedChange={(v) => patchPrivacy({ observe_screen_continuous: v })}
                    label="Observe Screen in Continuous Mode"
                  />
                  {!draft.privacy.allow_screen_capture && (
                    <p className="mt-1 flex items-start gap-2 text-[11.5px] leading-relaxed text-muted-foreground">
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                      “Allow screen capture” above is off, so screen observation cannot run.
                    </p>
                  )}
                  {cloudBlocksObservation && (
                    <p className="mt-1 flex items-start gap-2 text-[11.5px] leading-relaxed text-muted-foreground">
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                      The cloud provider is selected and desktop context sharing is off, so observation stays off. Switch to local Ollama or turn on context sharing in Settings → AI engine. Pictures are never sent to a cloud provider.
                    </p>
                  )}
                </div>

                <div className="mt-4 grid gap-4 border-t border-border/60 pt-4 sm:grid-cols-2">
                  <div>
                    <label htmlFor="set-observe-frequency" className="label-mono mb-1.5 block text-[10px]">
                      Screen Observation Frequency
                    </label>
                    <Select
                      value={String(draft.privacy.observe_interval_secs)}
                      onValueChange={(v) => patchPrivacy({ observe_interval_secs: Number(v) })}
                    >
                      <SelectTrigger id="set-observe-frequency" className="h-10 w-full text-xs" aria-label="Screen Observation Frequency">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        {[2, 3, 5, 10, 15, 30].map((secs) => (
                          <SelectItem key={secs} value={String(secs)} className="text-xs">
                            Every {secs} seconds
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                    <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                      How often Sollstice checks the screen while observing. An unchanged screen is skipped without calling the vision model, so a shorter interval costs little.
                    </p>
                  </div>
                  <div>
                    <span className="label-mono mb-1.5 block text-[10px]">Pause Screen Observation</span>
                    <div className="flex flex-wrap gap-2">
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={toggleObservationPause}
                        disabled={!continuous || !observeOn}
                        className="h-10 gap-1.5 text-xs"
                        aria-label={observationPaused ? "Resume screen observation" : "Pause screen observation"}
                      >
                        {observationPaused ? <Play className="size-3.5" /> : <Pause className="size-3.5" />}
                        {observationPaused ? "Resume observation" : "Pause observation"}
                      </Button>
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        onClick={() => void observeNow()}
                        disabled={!observeActive || observationBusy}
                        className="h-10 gap-1.5 text-xs"
                        title="Check the screen now"
                      >
                        <RefreshCw className={cn("size-3.5", observationBusy && "animate-spin")} />
                        Check now
                      </Button>
                    </div>
                    <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                      {continuous
                        ? "Pause stops automatic checks immediately. It resets when continuous mode ends."
                        : "Pause is available while continuous conversation is on."}
                    </p>
                  </div>
                </div>

                <div className="mt-3 flex flex-wrap items-center gap-2">
                  <span
                    role="status"
                    className={cn(
                      "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-mono text-[10px] uppercase tracking-[0.05em]",
                      observationPill.on
                        ? "border-success/40 bg-success/10 text-success"
                        : "border-border bg-background/40 text-muted-foreground",
                    )}
                  >
                    <span className={cn("size-1.5 rounded-full", observationPill.on ? "bg-success" : "bg-muted-foreground/60")} />
                    {observationPill.text}
                  </span>
                  {observeOn && observationAt && (
                    <span className="font-mono text-[10.5px] text-muted-foreground/80">
                      last check {new Date(observationAt).toLocaleTimeString()}
                    </span>
                  )}
                </div>
                {observationError && (
                  <p className="mt-2 flex items-start gap-2 rounded-xl border border-warning/35 bg-warning/8 px-3 py-2 text-[11.5px] leading-relaxed text-muted-foreground" role="alert">
                    <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                    <span>{observationError}</span>
                  </p>
                )}
                {observation && (
                  <div className="mt-3 rounded-xl border border-border/70 bg-background/40 p-3 text-[11.5px] leading-relaxed text-muted-foreground" aria-live="polite">
                    <p className="mb-1 font-mono text-[10px] uppercase tracking-[0.05em] text-muted-foreground/80">
                      Latest observation · {observation.changed ? "screen changed" : "screen unchanged"} · {observation.skipped ? "skipped for privacy" : `${observation.elements_count} controls read`}
                    </p>
                    <p className="whitespace-pre-wrap break-words text-foreground/90">
                      {(observation.description || observation.summary || "Nothing was read.").slice(0, 420)}
                    </p>
                    {observation.note && <p className="mt-1 text-[11px] text-muted-foreground/80">{observation.note}</p>}
                  </div>
                )}

                <div className="mt-3 grid gap-4 rounded-xl border border-border/70 bg-background/40 p-3.5 text-[12px] leading-relaxed text-muted-foreground md:grid-cols-2">
                  <div>
                    <p className="mb-2 flex items-center gap-1.5 text-[12px] font-medium text-foreground">
                      <Check className="size-3.5 text-success" /> How observation works
                    </p>
                    <ul className="space-y-1.5">
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-success" />
                        <span>Runs only while <span className="text-foreground">continuous conversation is on</span> and this switch is on. It stops the moment continuous mode ends.</span>
                      </li>
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-success" />
                        <span>Each check compares the picture with the last one. Only when the screen or active window <span className="text-foreground">actually changed</span> does the local vision model describe it and Windows UI Automation read the visible controls and text.</span>
                      </li>
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-success" />
                        <span>An <span className="text-foreground">“Observing”</span> chip appears in the island while active, with a pause button there and here. The latest observation is shown above.</span>
                      </li>
                    </ul>
                  </div>
                  <div>
                    <p className="mb-2 flex items-center gap-1.5 text-[12px] font-medium text-foreground">
                      <AlertTriangle className="size-3.5 text-warning" /> Privacy limits
                    </p>
                    <ul className="space-y-1.5">
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-warning" />
                        <span><span className="text-foreground">Local only.</span> Pictures are processed by your Ollama vision model and never saved to disk or sent to a cloud provider. With the cloud provider selected, observation stays off unless desktop context sharing is on (text only; the picture is never sent).</span>
                      </li>
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-warning" />
                        <span>Windows security and sign-in screens are skipped, and <span className="text-foreground">password fields are never read or filled</span>. Elevated windows and DRM-protected content may not be captured.</span>
                      </li>
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-warning" />
                        <span>Pause stops automatic checks at once. Explicit requests (Use screen, Analyse, the agent's <span className="text-foreground">screenshot</span> tool) still work while paused, and each one is shown in the chat.</span>
                      </li>
                    </ul>
                  </div>
                </div>
              </SettingCard>

              <SettingCard
                icon={Zap}
                title="Auto-Allow"
                description="Approve routine, non-destructive requests automatically instead of confirming each one. The choice is saved in your settings and applies to new chats and after a restart. Other approvals stay one-time decisions."
              >
                <ToggleRow
                  icon={Zap}
                  title="Auto-Allow Permissions"
                  description="Automatically approve permitted actions without asking for confirmation each time."
                  checked={draft.privacy.auto_allow_permissions}
                  onCheckedChange={(v) => patchPrivacy({ auto_allow_permissions: v })}
                  label="Auto-Allow Permissions"
                />
                <div className="mt-2 flex flex-wrap items-center gap-2">
                  <span
                    role="status"
                    className={cn(
                      "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-mono text-[10px] uppercase tracking-[0.05em]",
                      draft.privacy.auto_allow_permissions
                        ? "border-success/40 bg-success/10 text-success"
                        : "border-border bg-background/40 text-muted-foreground",
                    )}
                  >
                    <span className={cn("size-1.5 rounded-full", draft.privacy.auto_allow_permissions ? "bg-success" : "bg-muted-foreground/60")} />
                    {draft.privacy.auto_allow_permissions ? "On · routine actions run without a dialog" : "Off · every gated action asks first"}
                  </span>
                </div>
                <div className="mt-3 grid gap-4 rounded-xl border border-border/70 bg-background/40 p-3.5 text-[12px] leading-relaxed text-muted-foreground md:grid-cols-2">
                  <div>
                    <p className="mb-2 flex items-center gap-1.5 text-[12px] font-medium text-foreground">
                      <Check className="size-3.5 text-success" /> Approved automatically when on
                    </p>
                    <ul className="space-y-1.5">
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-success" />
                        <span><span className="text-foreground">Reading files</span> in your home folder. Credential stores, browser profiles and Sollstice's own data stay blocked.</span>
                      </li>
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-success" />
                        <span><span className="text-foreground">Creating folders</span>, opening registered apps from the Start Menu or Windows, and opening http(s) links in your default browser.</span>
                      </li>
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-success" />
                        <span>Actions that never ask anyway: folder listing, file and app searches, app and window lists, system or desktop information, pointer moves, memory and plan updates.</span>
                      </li>
                    </ul>
                  </div>
                  <div>
                    <p className="mb-2 flex items-center gap-1.5 text-[12px] font-medium text-foreground">
                      <AlertTriangle className="size-3.5 text-warning" /> Never approved by Auto-Allow
                    </p>
                    <ul className="space-y-1.5">
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-warning" />
                        <span><span className="text-foreground">Writing, overwriting or deleting files</span>, terminal commands and code execution, clipboard access and window changes always ask.</span>
                      </li>
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-warning" />
                        <span><span className="text-foreground">Clicks, scrolling, dragging, UI-control actions, typing and key presses</span> are never approved automatically; they still follow the “Ask before…” switches below.</span>
                      </li>
                      <li className="flex items-start gap-2">
                        <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-warning" />
                        <span><span className="text-foreground">Programs found on disk</span> whose identity is not verified, and every plugin or MCP tool, keep their confirmation.</span>
                      </li>
                    </ul>
                  </div>
                </div>
                <p className="mt-3 text-[11.5px] leading-relaxed text-muted-foreground">
                  Auto-Allow never bypasses Windows security prompts or Sollstice's own limits: file tools stay inside your home folder, shells, scripts and installers stay refused, and every action is still logged.
                </p>
              </SettingCard>

              <SettingCard
                icon={ShieldCheck}
                title="Agent confirmations"
                description="These gates are enforced in Sollstice's Rust backend. A model cannot bypass them through prompting. Each approval shows the exact action and waits for your decision."
              >
                <div>
                  <ToggleRow
                    icon={MousePointerClick}
                    title="Ask before clicks"
                    description="Every agent click (left, right, double), scroll, drag and UI-control click or invoke shows what it will do before it runs."
                    checked={draft.privacy.confirm_clicks}
                    onCheckedChange={(v) => patchPrivacy({ confirm_clicks: v })}
                    label="Confirm clicks"
                  />
                  <ToggleRow
                    icon={Keyboard}
                    title="Ask before typing and key presses"
                    description="Shows the text or key combination before simulated keystrokes go to the focused window. UI-control actions that fill a text field follow this switch too."
                    checked={draft.privacy.confirm_typing}
                    onCheckedChange={(v) => patchPrivacy({ confirm_typing: v })}
                    label="Confirm typing and key presses"
                  />
                  <ToggleRow
                    icon={AppWindow}
                    title="Ask before opening apps and links"
                    description="Shows the exact program or http(s) URL before launching it. Shells, scripts and installers are always refused."
                    checked={draft.privacy.confirm_launch}
                    onCheckedChange={(v) => patchPrivacy({ confirm_launch: v })}
                    label="Confirm app launches and links"
                  />
                  <ToggleRow
                    icon={FileText}
                    title="Ask before reading or writing files"
                    description="Shows the home-relative path and size. File tools are confined to your home folder, and credential stores, browser profiles and Sollstice's data folder are always blocked."
                    checked={draft.privacy.confirm_files}
                    onCheckedChange={(v) => patchPrivacy({ confirm_files: v })}
                    label="Confirm file access"
                  />
                </div>
                {(draft.privacy.auto_allow_permissions || !draft.privacy.confirm_clicks || !draft.privacy.confirm_typing || !draft.privacy.confirm_launch || !draft.privacy.confirm_files) && (
                  <p className="mt-4 flex items-start gap-2 rounded-xl border border-warning/35 bg-warning/8 px-3.5 py-2.5 text-[12px] leading-relaxed text-muted-foreground">
                    <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                    <span>
                      {draft.privacy.auto_allow_permissions
                        ? "Auto-Allow Permissions is on: routine reads, folder creation, registered app launches and links run without asking. Writes, deletion, clipboard, window changes, terminal, code, unknown programs and plugin or MCP tools still ask whenever they need approval; clicks, typing and key presses follow the switches below. Turn Auto-Allow off to confirm every gated action again."
                        : "One or more confirmations are off. The agent can perform those actions without asking. Leave them on unless you are actively supervising a task."}
                      {draft.privacy.auto_allow_permissions &&
                        (!draft.privacy.confirm_clicks || !draft.privacy.confirm_typing || !draft.privacy.confirm_launch || !draft.privacy.confirm_files) &&
                        " One or more individual confirmations are also off."}
                    </span>
                  </p>
                )}
              </SettingCard>

              <SettingCard icon={Info} title="What leaves this PC?" description="Sollstice has no servers, accounts or analytics. Network traffic happens only in these cases:">
                <ul className="space-y-2 text-[12.5px] leading-relaxed text-muted-foreground">
                  <li className="flex items-start gap-2.5">
                    <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-ember" />
                    <span><span className="text-foreground">Ollama.</span> Chats, images, memory context and tool results go to the Ollama address above. With a localhost address they stay on this machine.</span>
                  </li>
                  <li className="flex items-start gap-2.5">
                    <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-ember" />
                    <span><span className="text-foreground">Gemini text-to-speech (optional).</span> When Gemini is selected as the speech output, reply text is sent to Google's Gemini API with your API key. The key is stored in Windows Credential Manager and never leaves this PC except in the request to Google.</span>
                  </li>
                  <li className="flex items-start gap-2.5">
                    <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-ember" />
                    <span><span className="text-foreground">OpenAI-compatible speech (optional).</span> Only if you choose that provider in Voice settings. Screenshots are never sent there.</span>
                  </li>
                  <li className="flex items-start gap-2.5">
                    <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-ember" />
                    <span><span className="text-foreground">Model downloads.</span> Pulling a model asks Ollama to fetch it from its public library.</span>
                  </li>
                  <li className="flex items-start gap-2.5">
                    <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-ember" />
                    <span><span className="text-foreground">Links you open.</span> When you or an approved agent action opens an http(s) link, your default browser fetches it.</span>
                  </li>
                </ul>
                <p className="mt-3 rounded-xl border border-border/70 bg-background/30 px-3.5 py-2.5 text-[11.5px] leading-relaxed text-muted-foreground">
                  <span className="text-foreground">Protected content:</span> Windows protected/DRM windows and password fields are not guaranteed to be blanked by screen capture. Close sensitive windows before capturing or analysing your screen.
                </p>
              </SettingCard>
            </TabsContent>

            {/* ------------------------------ Island ------------------------------ */}
            <TabsContent value="island" className="mt-0 space-y-5">
              <IslandSettings />
            </TabsContent>

            {/* ------------------------------ Shortcuts ------------------------------ */}
            <TabsContent value="shortcuts" className="mt-0 space-y-5">
              <ShortcutEditor />

              <SettingCard icon={Keyboard} title="In-app shortcuts" description="These work while the Sollstice window is focused.">
                <ul className="divide-y divide-border/60">
                  {IN_APP_SHORTCUTS.map((s) => (
                    <li key={s.label} className="flex items-center justify-between gap-4 py-2.5 first:pt-0 last:pb-0">
                      <span className="text-[13px] text-foreground">{s.label}</span>
                      <span className="flex shrink-0 items-center gap-1">
                        {s.keys.map((k, i) => (
                          <span key={`${s.label}-${k}-${i}`} className="flex items-center gap-1">
                            {i > 0 && <span className="text-[10px] text-muted-foreground/50">+</span>}
                            <Kbd>{k}</Kbd>
                          </span>
                        ))}
                      </span>
                    </li>
                  ))}
                </ul>
              </SettingCard>
            </TabsContent>

            {/* ------------------------------ Data & about ------------------------------ */}
            <TabsContent value="data" className="mt-0 space-y-5">
              <SettingCard icon={Database} title="Your local data" description="Everything Sollstice stores lives in one folder on this computer. Nothing is synced anywhere.">
                <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                  {[
                    { label: "Conversations", value: stats?.conversations ?? 0, icon: Sparkles },
                    { label: "Messages", value: stats?.messages ?? 0, icon: FileText },
                    { label: "Memories", value: stats?.memories ?? 0, icon: BookMarked },
                    { label: "Actions logged", value: stats?.actions ?? 0, icon: ScanEye },
                  ].map((s) => {
                    const Icon = s.icon;
                    return (
                      <div key={s.label} className="rounded-xl border border-border/80 bg-background/30 px-3.5 py-3">
                        <Icon className="size-3.5 text-ember" />
                        <p className="mt-2 font-display text-[22px] font-semibold leading-none tracking-[-0.02em]">{s.value}</p>
                        <p className="mt-1.5 font-mono text-[10px] uppercase tracking-[0.07em] text-muted-foreground">{s.label}</p>
                      </div>
                    );
                  })}
                </div>

                <div className="mt-4 space-y-2">
                  <div className="flex flex-wrap items-center gap-2 rounded-xl border border-border/80 bg-background/30 px-3.5 py-2.5">
                    <FolderOpen className="size-3.5 shrink-0 text-muted-foreground" />
                    <span className="label-mono shrink-0 text-[10px]">Data folder</span>
                    <span className="min-w-0 flex-1 break-all font-mono text-[11px] text-foreground">{appInfo?.data_dir ?? "—"}</span>
                    <button type="button" onClick={() => void copyPath(appInfo?.data_dir ?? "", "Data folder path")} aria-label="Copy data folder path" className="flex size-7 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground">
                      <Copy className="size-3.5" />
                    </button>
                  </div>
                  <div className="flex flex-wrap items-center gap-2 rounded-xl border border-border/80 bg-background/30 px-3.5 py-2.5">
                    <Database className="size-3.5 shrink-0 text-muted-foreground" />
                    <span className="label-mono shrink-0 text-[10px]">Database</span>
                    <span className="min-w-0 flex-1 break-all font-mono text-[11px] text-foreground">{appInfo?.db_path ?? "—"}</span>
                    <span className="shrink-0 font-mono text-[10.5px] text-muted-foreground">{formatBytes(stats?.database_bytes ?? 0)}</span>
                  </div>
                </div>

                <div className="mt-4 grid gap-2.5 sm:grid-cols-2">
                  <div className="rounded-xl border border-border/80 bg-background/30 p-3.5">
                    <p className="text-[12.5px] font-medium text-foreground">Export a copy</p>
                    <p className="mt-1 text-[11.5px] leading-relaxed text-muted-foreground">
                      Writes a pretty-printed JSON file with conversations, memories and settings (API keys removed, image pixels excluded) to your Downloads folder.
                    </p>
                    <Button type="button" variant="outline" size="sm" onClick={() => void exportData()} disabled={exporting} className="mt-3 h-8 gap-1.5 text-xs">
                      {exporting ? <Loader2 className="size-3.5 animate-spin" /> : <Download className="size-3.5" />}
                      Export to Downloads
                    </Button>
                  </div>
                  <div className="rounded-xl border border-destructive/30 bg-destructive/[0.05] p-3.5">
                    <p className="text-[12.5px] font-medium text-foreground">Delete all chats & memories</p>
                    <p className="mt-1 text-[11.5px] leading-relaxed text-muted-foreground">
                      Removes conversations, messages, memories and the desktop action log. Settings, installed models and files outside Sollstice are not touched. This cannot be undone.
                    </p>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => setConfirmClear(true)}
                      className="mt-3 h-8 gap-1.5 border-destructive/35 text-xs text-destructive hover:bg-destructive/10 hover:text-destructive"
                    >
                      <Trash2 className="size-3.5" /> Clear all data…
                    </Button>
                  </div>
                </div>
              </SettingCard>

              <SettingCard icon={Info} title="About Sollstice" description="An original, open-source desktop assistant. Not affiliated with Metis or any other product.">
                <div className="flex flex-wrap items-center gap-4">
                  <img src="/brand/sollstice-mark-tile.svg" alt="Sollstice" className="size-14 rounded-2xl border border-border/80" />
                  <div className="min-w-0 flex-1">
                    <p className="font-display text-[17px] font-semibold tracking-[-0.015em]">Sollstice</p>
                    <p className="mt-0.5 font-mono text-[11px] text-muted-foreground">
                      Version {appInfo?.version ?? "0.1.0"} · {appInfo?.os === "windows" ? "Windows" : (appInfo?.os ?? "desktop")} · Apache-2.0
                    </p>
                  </div>
                </div>
                <dl className="mt-4 grid gap-x-6 gap-y-2.5 text-[12px] leading-relaxed sm:grid-cols-2">
                  <div>
                    <dt className="label-mono text-[10px]">Core</dt>
                    <dd className="mt-0.5 text-muted-foreground">Rust backend, Tauri 2 desktop shell, React + TypeScript interface.</dd>
                  </div>
                  <div>
                    <dt className="label-mono text-[10px]">AI</dt>
                    <dd className="mt-0.5 text-muted-foreground">Ollama for local chat, vision and tool calling. No cloud account needed.</dd>
                  </div>
                  <div>
                    <dt className="label-mono text-[10px]">Storage</dt>
                    <dd className="mt-0.5 text-muted-foreground">SQLite with FTS5 memory search (falls back to LIKE if FTS5 is missing).</dd>
                  </div>
                  <div>
                    <dt className="label-mono text-[10px]">Interface libraries</dt>
                    <dd className="mt-0.5 text-muted-foreground">shadcn/ui, Magic UI, Aceternity UI, React Bits, Lucide. See NOTICE for credits.</dd>
                  </div>
                </dl>
              </SettingCard>
            </TabsContent>
          </div>
        </div>
      </Tabs>

      {/* Delete model confirmation */}
      <AlertDialog open={!!deletingModel} onOpenChange={(open) => !open && !deletingModelBusy && setDeletingModel(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle className="font-display">Delete {deletingModel?.name}?</AlertDialogTitle>
            <AlertDialogDescription>
              This removes the model files ({deletingModel ? formatModelSize(deletingModel.size) : ""}) from Ollama on this PC. You
              can download the model again later. If it is your current chat or vision model, Sollstice clears that selection.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={deletingModelBusy}>Keep model</AlertDialogCancel>
            <AlertDialogAction
              disabled={deletingModelBusy}
              onClick={(e) => {
                e.preventDefault();
                void confirmDeleteModel();
              }}
              className="bg-destructive text-white hover:bg-destructive/90"
            >
              {deletingModelBusy ? <Loader2 className="size-3.5 animate-spin" /> : <Trash2 className="size-3.5" />}
              Delete model
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      {/* Clear all data confirmation */}
      <AlertDialog open={confirmClear} onOpenChange={(open) => !open && !clearing && setConfirmClear(false)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle className="font-display">Delete all chats, memories and actions?</AlertDialogTitle>
            <AlertDialogDescription>
              This permanently removes every conversation, message, saved memory and desktop action log from this computer. Your
              settings, Ollama models and other files stay. There is no undo. Export a copy first if you might want it later.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={clearing}>Keep my data</AlertDialogCancel>
            <AlertDialogAction
              disabled={clearing}
              onClick={(e) => {
                e.preventDefault();
                void doClearAll();
              }}
              className="bg-destructive text-white hover:bg-destructive/90"
            >
              {clearing ? <Loader2 className="size-3.5 animate-spin" /> : <Trash2 className="size-3.5" />}
              Delete everything
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

