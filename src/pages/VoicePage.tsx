import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  AudioLines,
  Check,
  Cloud,
  Download,
  Eye,
  EyeOff,
  Info,
  KeyRound,
  Loader2,
  Mic,
  Radio,
  RefreshCw,
  ScanEye,
  Send,
  ShieldCheck,
  Sparkles,
  Square,
  Trash2,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { useStore } from "@/store";
import { call, errorMessage, on } from "@/lib/api";
import { formatClock, prettyShortcut } from "@/lib/format";
import { microphoneErrorMessage, openMicrophone } from "@/lib/speech";
import type { SecretStatus, SttEngineStatus, SttInstallProgress, TtsProvider, VoiceSettings } from "@/lib/types";
import { ActiveModelsCard } from "@/components/ActiveModels";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Switch } from "@/components/ui/switch";
import { Slider } from "@/components/ui/slider";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { PageHeader, SectionLabel } from "@/components/layout/PageHeader";

const OPENAI_VOICES = ["alloy", "ash", "ballad", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer", "verse"];

/** Current supported Gemini TTS models (December 2026). The 2.5 preview TTS
 *  models were shut down on 17 November 2026 and are intentionally absent. */
const GEMINI_MODELS: { id: string; label: string }[] = [
  { id: "gemini-3.8-flash-tts", label: "Gemini 3.8 Flash TTS · best quality (recommended)" },
  { id: "gemini-3.8-flash-lite-tts", label: "Gemini 3.8 Flash-Lite TTS · lowest latency" },
];

/** Local Whisper models when the engine status has not loaded yet. */
const LOCAL_STT_MODELS: { id: string; label: string; description: string }[] = [
  {
    id: "large-v3-turbo",
    label: "Whisper Large v3 Turbo",
    description: "Best accuracy for accents, noise, punctuation and full sentences. About 547 MB.",
  },
  {
    id: "small",
    label: "Whisper Small",
    description: "Lighter and faster on older PCs without a GPU. About 181 MB.",
  },
];

function EngineChip({ ok, label }: { ok: boolean; label: string }) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 rounded-full border px-2 py-0.5",
        ok ? "border-success/30 bg-success/8 text-success" : "border-border bg-background/40 text-muted-foreground",
      )}
    >
      {ok ? <Check className="size-2.5" /> : <X className="size-2.5" />}
      {label}
    </span>
  );
}

const GEMINI_VOICES: { name: string; style: string }[] = [
  { name: "Zephyr", style: "Bright" },
  { name: "Puck", style: "Upbeat" },
  { name: "Charon", style: "Informative" },
  { name: "Kore", style: "Firm" },
  { name: "Fenrir", style: "Excitable" },
  { name: "Leda", style: "Youthful" },
  { name: "Orus", style: "Firm" },
  { name: "Aoede", style: "Breezy" },
  { name: "Callirrhoe", style: "Easy-going" },
  { name: "Autonoe", style: "Bright" },
  { name: "Enceladus", style: "Breathy" },
  { name: "Iapetus", style: "Clear" },
  { name: "Umbriel", style: "Easy-going" },
  { name: "Algieba", style: "Smooth" },
  { name: "Despina", style: "Smooth" },
  { name: "Erinome", style: "Clear" },
  { name: "Algenib", style: "Gravelly" },
  { name: "Rasalgethi", style: "Informative" },
  { name: "Laomedeia", style: "Upbeat" },
  { name: "Achernar", style: "Soft" },
  { name: "Alnilam", style: "Firm" },
  { name: "Schedar", style: "Even" },
  { name: "Gacrux", style: "Mature" },
  { name: "Pulcherrima", style: "Forward" },
  { name: "Achird", style: "Friendly" },
  { name: "Zubenelgenubi", style: "Casual" },
  { name: "Vindemiatrix", style: "Gentle" },
  { name: "Sadachbia", style: "Lively" },
  { name: "Sadaltager", style: "Knowledgeable" },
  { name: "Sulafat", style: "Warm" },
];

export function VoicePage() {
  const settings = useStore((s) => s.settings);
  const voiceStatus = useStore((s) => s.voiceStatus);
  const audioInputs = useStore((s) => s.audioInputs);
  const audioOutputs = useStore((s) => s.audioOutputs);
  const voiceDraft = useStore((s) => s.voiceDraft);
  const voiceError = useStore((s) => s.voiceError);
  const isListening = useStore((s) => s.isListening);
  const listeningMode = useStore((s) => s.listeningMode);
  const sttPartial = useStore((s) => s.sttPartial);
  const finalizing = useStore((s) => s.finalizing);
  const continuous = useStore((s) => s.continuous);
  const observeOn = useStore((s) => s.observeOn);
  const observationPaused = useStore((s) => s.observationPaused);
  const voiceCapture = useStore((s) => s.voiceCapture);
  const wakeActive = useStore((s) => s.wakeActive);
  const wakeLastHeard = useStore((s) => s.wakeLastHeard);
  const wakeTrigger = useStore((s) => s.wakeTrigger);
  const speaking = useStore((s) => s.speaking);
  const speechError = useStore((s) => s.speechError);
  const speechState = useStore((s) => s.speechState);
  const stream = useStore((s) => s.stream);

  const setVoiceDraft = useStore((s) => s.setVoiceDraft);
  const setVoiceError = useStore((s) => s.setVoiceError);
  const clearVoiceCapture = useStore((s) => s.clearVoiceCapture);
  const sendVoiceDraft = useStore((s) => s.sendVoiceDraft);
  const startListening = useStore((s) => s.startListening);
  const stopListening = useStore((s) => s.stopListening);
  const cancelCapture = useStore((s) => s.cancelCapture);
  const toggleContinuous = useStore((s) => s.toggleContinuous);
  const startWake = useStore((s) => s.startWake);
  const stopWake = useStore((s) => s.stopWake);
  const speakText = useStore((s) => s.speakText);
  const stopSpeaking = useStore((s) => s.stopSpeaking);
  const updateSettings = useStore((s) => s.updateSettings);
  const refreshVoiceStatus = useStore((s) => s.refreshVoiceStatus);
  const refreshAudioInputs = useStore((s) => s.refreshAudioInputs);
  const refreshAudioOutputs = useStore((s) => s.refreshAudioOutputs);
  const pushToast = useStore((s) => s.pushToast);

  const voice = settings?.voice;
  const [wakePhrase, setWakePhrase] = useState(voice?.wake_word ?? "hey sollstice");
  // The Gemini style hint is saved on blur/Enter, not on every keystroke, so
  // typing does not rewrite settings.json dozens of times or race itself.
  const [styleDraft, setStyleDraft] = useState(voice?.gemini_style ?? "");
  const [rate, setRate] = useState([voice?.rate ?? 0]);
  const [volume, setVolume] = useState([voice?.volume ?? 100]);
  const [speed, setSpeed] = useState([voice?.speed ?? 1]);
  const [vadSilence, setVadSilence] = useState([voice?.vad_silence_ms ?? 1200]);
  const [vadMax, setVadMax] = useState([voice?.vad_max_seconds ?? 15]);
  const [testText, setTestText] = useState("Hi, I'm Sollstice. I run on your computer, and your data stays with you.");
  // OpenAI-compatible speech provider key: Windows Credential Manager only.
  const [openaiStatus, setOpenaiStatus] = useState<SecretStatus | null>(null);
  const [openaiKeyInput, setOpenaiKeyInput] = useState("");
  const [showOpenaiKey, setShowOpenaiKey] = useState(false);
  const [openaiBusy, setOpenaiBusy] = useState(false);
  const [openaiKeyError, setOpenaiKeyError] = useState<string | null>(null);
  const [baseUrl, setBaseUrl] = useState(voice?.openai_base_url ?? "https://api.openai.com/v1");
  const [ttsModel, setTtsModel] = useState(voice?.openai_tts_model ?? "gpt-4o-mini-tts");
  const [ttsVoice, setTtsVoice] = useState(voice?.openai_tts_voice ?? "alloy");
  const [sttModel, setSttModel] = useState(voice?.openai_stt_model ?? "whisper-1");
  const [savingProviders, setSavingProviders] = useState(false);

  // Local Whisper engine: installed pieces, warm server and download progress.
  const [engine, setEngine] = useState<SttEngineStatus | null>(null);
  const [engineError, setEngineError] = useState<string | null>(null);
  const [engineBusy, setEngineBusy] = useState(false);
  const [engineProgress, setEngineProgress] = useState<SttInstallProgress | null>(null);

  // Gemini key: lives in Windows Credential Manager, never in settings.
  const [geminiStatus, setGeminiStatus] = useState<SecretStatus | null>(null);
  const [geminiKeyInput, setGeminiKeyInput] = useState("");
  const [showGeminiKey, setShowGeminiKey] = useState(false);
  const [geminiBusy, setGeminiBusy] = useState(false);
  const [geminiKeyError, setGeminiKeyError] = useState<string | null>(null);

  // Microphone picker and live input test (browser capture path used by
  // Local Whisper, the OpenAI-compatible endpoint and wake-word listening).
  const [micTesting, setMicTesting] = useState(false);
  const [micStarting, setMicStarting] = useState(false);
  const [micLevel, setMicLevel] = useState(0);
  const [micDb, setMicDb] = useState<number | null>(null);
  const [micTestError, setMicTestError] = useState<string | null>(null);
  const [micTestLabel, setMicTestLabel] = useState("");
  const [micTestFallback, setMicTestFallback] = useState(false);
  const [micRefreshing, setMicRefreshing] = useState(false);
  const [speakerRefreshing, setSpeakerRefreshing] = useState(false);
  const micTestToken = useRef(0);
  const micStreamRef = useRef<MediaStream | null>(null);
  const micCtxRef = useRef<AudioContext | null>(null);
  const micRafRef = useRef<number | null>(null);

  // Stop the animation loop, audio context and microphone tracks. Increments
  // the token so any pending openMicrophone/AnimationFrame work is ignored.
  const releaseMicTest = () => {
    micTestToken.current += 1;
    if (micRafRef.current !== null) {
      cancelAnimationFrame(micRafRef.current);
      micRafRef.current = null;
    }
    try {
      void micCtxRef.current?.close().catch(() => {});
    } catch {
      /* ignore */
    }
    micCtxRef.current = null;
    if (micStreamRef.current) {
      micStreamRef.current.getTracks().forEach((t) => t.stop());
      micStreamRef.current = null;
    }
  };

  const loadGeminiStatus = async () => {
    try {
      setGeminiStatus(await call<SecretStatus>("get_gemini_key_status"));
    } catch (e) {
      setGeminiKeyError(errorMessage(e));
    }
  };

  const loadOpenaiStatus = async () => {
    try {
      setOpenaiStatus(await call<SecretStatus>("get_openai_key_status"));
    } catch (e) {
      setOpenaiKeyError(errorMessage(e));
    }
  };

  const loadEngine = async () => {
    try {
      setEngine(await call<SttEngineStatus>("get_stt_engine_status"));
      setEngineError(null);
    } catch (e) {
      setEngineError(errorMessage(e));
    }
  };

  useEffect(() => {
    void refreshVoiceStatus();
    void loadGeminiStatus();
    void loadOpenaiStatus();
    void refreshAudioInputs();
    void refreshAudioOutputs();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refreshVoiceStatus, refreshAudioInputs, refreshAudioOutputs]);

  const sttProvider = voice?.stt_provider;
  const sttModelId = voice?.stt_model;
  useEffect(() => {
    if (sttProvider === "local") void loadEngine();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sttProvider, sttModelId]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void on<SttInstallProgress>("stt:install_progress", (p) => setEngineProgress(p)).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!voice) return;
    setWakePhrase(voice.wake_word);
    setStyleDraft(voice.gemini_style);
    setRate([voice.rate]);
    setVolume([voice.volume]);
    setSpeed([voice.speed]);
    setVadSilence([voice.vad_silence_ms]);
    setVadMax([voice.vad_max_seconds]);
    setBaseUrl(voice.openai_base_url);
    setTtsModel(voice.openai_tts_model);
    setTtsVoice(voice.openai_tts_voice);
    setSttModel(voice.openai_stt_model);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    voice?.wake_word,
    voice?.rate,
    voice?.volume,
    voice?.speed,
    voice?.vad_silence_ms,
    voice?.vad_max_seconds,
    voice?.openai_base_url,
    voice?.openai_tts_model,
    voice?.openai_tts_voice,
    voice?.openai_stt_model,
    voice?.gemini_style,
  ]);

  const selectedMicId = (voice?.input_device_id ?? "").trim();
  const selectedMicDevice = audioInputs?.devices.find((d) => d.id === selectedMicId) ?? null;
  const defaultMicName = audioInputs?.default_name ?? audioInputs?.devices.find((d) => d.is_default)?.name ?? null;
  const selectedMicUnavailable = !!selectedMicId && !!audioInputs && !selectedMicDevice;

  // Stop the input test when the chosen microphone changes, when a voice
  // capture starts (it needs the microphone), and when the page unmounts.
  useEffect(() => {
    releaseMicTest();
    setMicStarting(false);
    setMicTesting(false);
    setMicLevel(0);
    setMicDb(null);
    setMicTestLabel("");
    setMicTestFallback(false);
    setMicTestError(null);
  }, [voice?.input_device_id, isListening]);

  useEffect(() => {
    return () => releaseMicTest();
  }, []);

  if (!settings || !voice) return null;

  const stopMicTest = () => {
    releaseMicTest();
    setMicStarting(false);
    setMicTesting(false);
    setMicLevel(0);
    setMicDb(null);
    setMicTestLabel("");
    setMicTestFallback(false);
  };

  const refreshMics = async () => {
    if (micRefreshing) return;
    setMicRefreshing(true);
    try {
      await refreshAudioInputs();
    } finally {
      setMicRefreshing(false);
    }
  };

  const refreshSpeakers = async () => {
    if (speakerRefreshing) return;
    setSpeakerRefreshing(true);
    try {
      await refreshAudioOutputs();
    } finally {
      setSpeakerRefreshing(false);
    }
  };

  const startMicTest = async () => {
    if (micStarting) return;
    stopMicTest();
    const token = micTestToken.current;
    setMicTestError(null);
    setMicStarting(true);
    try {
      const opened = await openMicrophone(
        { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
        { deviceId: selectedMicId, deviceName: selectedMicDevice?.name ?? "" },
      );
      if (token !== micTestToken.current) {
        opened.stream.getTracks().forEach((t) => t.stop());
        return;
      }
      micStreamRef.current = opened.stream;
      const Ctor =
        window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!Ctor) throw new Error("Audio capture is not available in this window.");
      const ctx = new Ctor();
      micCtxRef.current = ctx;
      if (ctx.state === "suspended") await ctx.resume().catch(() => {});
      if (token !== micTestToken.current) {
        opened.stream.getTracks().forEach((t) => t.stop());
        void ctx.close().catch(() => {});
        return;
      }
      const source = ctx.createMediaStreamSource(opened.stream);
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 1024;
      analyser.smoothingTimeConstant = 0.4;
      source.connect(analyser);
      setMicTestLabel(opened.label || selectedMicDevice?.name || defaultMicName || "microphone");
      setMicTestFallback(!!selectedMicId && opened.usedDefault);
      setMicTesting(true);
      setMicStarting(false);
      const samples = new Float32Array(analyser.fftSize);
      let lastPaint = 0;
      const tick = (now: number) => {
        if (token !== micTestToken.current) return;
        if (now - lastPaint >= 65) {
          lastPaint = now;
          analyser.getFloatTimeDomainData(samples);
          let sum = 0;
          for (let i = 0; i < samples.length; i++) sum += samples[i] * samples[i];
          const rms = Math.sqrt(sum / samples.length);
          const db = 20 * Math.log10(Math.max(rms, 1e-5));
          setMicDb(db);
          setMicLevel(Math.max(0, Math.min(100, ((db + 60) / 55) * 100)));
        }
        micRafRef.current = requestAnimationFrame(tick);
      };
      micRafRef.current = requestAnimationFrame(tick);
    } catch (e) {
      if (token !== micTestToken.current) return;
      releaseMicTest();
      setMicStarting(false);
      setMicTesting(false);
      setMicTestError(microphoneErrorMessage(e));
    }
  };

  // Read the latest settings from the store at call time so rapid edits (or a
  // slider commit right after a toggle) never overwrite each other with a
  // stale render snapshot.
  const patchVoice = async (patch: Partial<VoiceSettings>) => {
    const cur = useStore.getState();
    const base = cur.settings;
    if (!base) return;
    await cur.updateSettings({ ...base, voice: { ...base.voice, ...patch } });
  };

  const saveWakeWord = async () => {
    const cleaned = wakePhrase.trim().toLowerCase() || "hey sollstice";
    setWakePhrase(cleaned);
    if (cleaned !== voice.wake_word) await patchVoice({ wake_word: cleaned });
  };

  const saveProviders = async () => {
    setSavingProviders(true);
    const saved = await updateSettings({
      ...settings,
      voice: {
        ...voice,
        openai_base_url: baseUrl.trim() || "https://api.openai.com/v1",
        openai_tts_model: ttsModel.trim() || "gpt-4o-mini-tts",
        openai_tts_voice: ttsVoice.trim() || "alloy",
        openai_stt_model: sttModel.trim() || "whisper-1",
      },
    });
    setSavingProviders(false);
    if (saved) pushToast("Provider settings saved.", "success");
  };

  const saveOpenaiKey = async () => {
    const raw = openaiKeyInput.trim();
    if (!raw) {
      setOpenaiKeyError("Paste the speech provider's API key first.");
      return;
    }
    setOpenaiBusy(true);
    setOpenaiKeyError(null);
    try {
      const status = await call<SecretStatus>("set_openai_api_key", { key: raw });
      setOpenaiStatus(status);
      setOpenaiKeyInput("");
      setShowOpenaiKey(false);
      pushToast("Speech provider API key saved in Windows Credential Manager.", "success");
    } catch (e) {
      setOpenaiKeyError(errorMessage(e));
    } finally {
      setOpenaiBusy(false);
    }
  };

  const removeOpenaiKey = async () => {
    setOpenaiBusy(true);
    setOpenaiKeyError(null);
    try {
      const status = await call<SecretStatus>("clear_openai_api_key");
      setOpenaiStatus(status);
      pushToast("Speech provider API key removed from Windows Credential Manager.", "success");
    } catch (e) {
      setOpenaiKeyError(errorMessage(e));
    } finally {
      setOpenaiBusy(false);
    }
  };

  const saveGeminiKey = async () => {
    const raw = geminiKeyInput.trim();
    if (!raw) {
      setGeminiKeyError("Paste a Gemini API key first.");
      return;
    }
    setGeminiBusy(true);
    setGeminiKeyError(null);
    try {
      const status = await call<SecretStatus>("set_gemini_api_key", { key: raw });
      setGeminiStatus(status);
      setGeminiKeyInput("");
      setShowGeminiKey(false);
      pushToast("Gemini API key saved in Windows Credential Manager.", "success");
    } catch (e) {
      setGeminiKeyError(errorMessage(e));
    } finally {
      setGeminiBusy(false);
    }
  };

  const removeGeminiKey = async () => {
    setGeminiBusy(true);
    setGeminiKeyError(null);
    try {
      const status = await call<SecretStatus>("clear_gemini_api_key");
      setGeminiStatus(status);
      pushToast("Gemini API key removed from Windows Credential Manager.", "success");
    } catch (e) {
      setGeminiKeyError(errorMessage(e));
    } finally {
      setGeminiBusy(false);
    }
  };

  const isCloudStt = voice.stt_provider === "openai";
  const isLocalWhisper = !isCloudStt;
  const selectedEngineModel = engine?.models.find((m) => m.id === voice.stt_model);
  const engineReady = !!engine && engine.engine_installed && engine.vad_installed && !!selectedEngineModel?.installed;
  const isGemini = voice.tts_provider === "gemini";
  const isOpenAiTts = voice.tts_provider === "openai";
  const isWindowsTts = voice.tts_provider === "windows";
  const isCloudTts = isGemini || isOpenAiTts;
  const needsProviderSave =
    baseUrl.trim() !== voice.openai_base_url ||
    ttsModel.trim() !== voice.openai_tts_model ||
    ttsVoice.trim() !== voice.openai_tts_voice ||
    sttModel.trim() !== voice.openai_stt_model;
  const cloudSttReady =
    !!openaiStatus?.configured && !!voice.openai_base_url.trim() && !!voice.openai_stt_model.trim();
  const sttReady = isCloudStt ? cloudSttReady : engineReady;
  const localSttOk = !!voiceStatus?.local_stt_available || engineReady;
  const localTtsOk = !!voiceStatus?.local_tts_available;

  const installEngine = async () => {
    if (engineBusy || !voice) return;
    setEngineBusy(true);
    setEngineError(null);
    setEngineProgress(null);
    try {
      const status = await call<SttEngineStatus>("install_stt_engine", { model: voice.stt_model });
      setEngine(status);
      setEngineProgress(null);
      pushToast("Local speech recognition is ready. Press the microphone and speak.", "success");
    } catch (e) {
      setEngineError(errorMessage(e));
      void loadEngine();
    } finally {
      setEngineBusy(false);
    }
  };
  const voices = voiceStatus?.voices ?? [];
  const wakeWord = voice.wake_word || "hey sollstice";
  const micSelectValue = selectedMicId
    ? selectedMicDevice
      ? selectedMicId
      : audioInputs
        ? "__unavailable__"
        : "__loading__"
    : "__default__";
  const currentMicText = !audioInputs
    ? "Checking microphones…"
    : selectedMicId
      ? selectedMicDevice
        ? selectedMicDevice.name
        : defaultMicName
          ? `${defaultMicName} (Windows default fallback)`
          : "Saved microphone not connected (using Windows default)"
      : defaultMicName
        ? `${defaultMicName} (Windows default)`
        : "No microphone found";

  const selectedSpeakerId = (voice.output_device_id ?? "").trim();
  const selectedSpeakerDevice = audioOutputs?.devices.find((d) => d.id === selectedSpeakerId) ?? null;
  const defaultSpeakerName = audioOutputs?.default_name ?? audioOutputs?.devices.find((d) => d.is_default)?.name ?? null;
  const selectedSpeakerUnavailable = !!selectedSpeakerId && !!audioOutputs && !selectedSpeakerDevice;
  const speakerSelectValue = selectedSpeakerId
    ? selectedSpeakerDevice
      ? selectedSpeakerId
      : audioOutputs
        ? "__unavailable__"
        : "__loading__"
    : "__default__";
  const currentSpeakerText = !audioOutputs
    ? "Checking speakers and headphones…"
    : selectedSpeakerId
      ? selectedSpeakerDevice
        ? selectedSpeakerDevice.name
        : defaultSpeakerName
          ? `${defaultSpeakerName} (Windows default fallback)`
          : "Saved output device not connected (using Windows default)"
      : defaultSpeakerName
        ? `${defaultSpeakerName} (Windows default)`
        : "No output device found";

  const holdLabel = prettyShortcut(settings.shortcuts.hold_to_talk || "Ctrl+Alt");
  const continuousLabel = prettyShortcut(settings.shortcuts.continuous_conversation || "Ctrl+Win");
  const interruptLabel = prettyShortcut(settings.shortcuts.interrupt || "Ctrl+Alt+X");
  const toggleMicLabel = prettyShortcut(settings.shortcuts.toggle_mic || "Ctrl+Alt+Shift+M");

  const geminiVoiceKnown = GEMINI_VOICES.some((v) => v.name === voice.gemini_voice);
  const geminiModelKnown = GEMINI_MODELS.some((m) => m.id === voice.gemini_model);
  const geminiConfigured = !!geminiStatus?.configured;
  const geminiVoice = geminiVoiceKnown ? voice.gemini_voice : "Kore";
  const geminiModel = geminiModelKnown ? voice.gemini_model : GEMINI_MODELS[0].id;

  const testDisabled =
    speaking ||
    !testText.trim() ||
    !voice.tts_enabled ||
    (isGemini && !geminiConfigured) ||
    (isOpenAiTts && !openaiStatus?.configured);
  const testBlockReason = !voice.tts_enabled
    ? "Text-to-speech is off. Turn it on above to test the voice."
    : isGemini && !geminiConfigured
      ? "Add your Gemini API key above to test Gemini speech."
      : isOpenAiTts && !openaiStatus?.configured
        ? "Save the OpenAI-compatible speech provider API key above to test this voice."
        : null;
  const wakeReady = isCloudStt ? cloudSttReady : engineReady;
  const wakeBlockReason = isCloudStt
    ? "Set up the OpenAI-compatible speech endpoint first: save its API key, base URL and transcription model under Providers & speech output."
    : "Set up Local Whisper first: download the speech engine and selected model under Providers & speech output.";

  const micClick = () => {
    if (isListening) {
      stopListening();
      return;
    }
    setVoiceError(null);
    void startListening("button");
  };

  const micBusy = isListening && (listeningMode === "button" || continuous);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        eyebrow="Voice · Speak, listen, interrupt"
        title="Voice"
        description="Talk to Sollstice with Local Whisper or an OpenAI-compatible speech endpoint, and hear replies through your chosen speakers or headphones. Dictation and text-to-speech have separate switches."
        actions={
          <Button type="button" variant="outline" size="sm" onClick={() => void refreshVoiceStatus()} className="h-8 gap-1.5 text-xs">
            <RefreshCw className="size-3.5" /> Refresh voices
          </Button>
        }
      />

      <div className="scrollbar-thin min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[1140px] space-y-5 px-8 py-6">
          <ActiveModelsCard />
          <div className="grid gap-5 lg:grid-cols-12">
            {/* Microphone / speech to text */}
            <section className="rounded-2xl border border-border bg-card p-5 lg:col-span-7">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                  <p className="label-mono mb-1.5">Speech to text</p>
                  <h2 className="font-display text-[18px] font-medium tracking-[-0.015em]">Speak to Sollstice</h2>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <span
                    className={cn(
                      "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-mono text-[10px]",
                      isCloudStt ? "border-info/35 bg-info/10 text-info" : "border-border bg-background/40 text-muted-foreground",
                    )}
                  >
                    {isCloudStt ? <Cloud className="size-3" /> : <AudioLines className="size-3" />}
                    {isCloudStt ? "OpenAI-compatible cloud" : "Local Whisper · offline"}
                  </span>
                  <label className="inline-flex items-center gap-2 rounded-full border border-border bg-background/40 py-1 pl-2.5 pr-1.5">
                    <span className="font-mono text-[10px] text-muted-foreground">Dictation</span>
                    <Switch
                      checked={voice.dictation_enabled}
                      onCheckedChange={(v) => {
                        if (!v) {
                          if (isListening) cancelCapture();
                          if (continuous) toggleContinuous();
                        }
                        void patchVoice({ dictation_enabled: v });
                      }}
                      aria-label="Enable dictation"
                      className="scale-90"
                    />
                  </label>
                </div>
              </div>

              {!voice.dictation_enabled && (
                <p className="mt-3 flex items-start gap-2 rounded-xl border border-warning/35 bg-warning/8 px-3.5 py-2.5 text-[12px] leading-relaxed text-muted-foreground">
                  <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                  Dictation is off. The microphone, hold-to-talk and continuous conversation are disabled; spoken replies still work if
                  text-to-speech is on.
                </p>
              )}

              {voice.dictation_enabled && !sttReady && (
                <p className="mt-3 flex items-start gap-2 rounded-xl border border-warning/40 bg-warning/8 px-3.5 py-2.5 text-[12px] leading-relaxed text-muted-foreground" role="alert">
                  <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                  <span>
                    {isCloudStt ? (
                      <>
                        <span className="text-foreground">Speech recognition is not set up yet.</span> Save the OpenAI-compatible speech
                        endpoint's API key (stored in Windows Credential Manager), base URL and transcription model under{" "}
                        <span className="text-foreground">Providers &amp; speech output</span> below, or switch to Local Whisper.
                      </>
                    ) : (
                      <>
                        <span className="text-foreground">Local Whisper is not set up yet.</span> Download the speech engine and selected
                        model under <span className="text-foreground">Providers &amp; speech output</span> below, or switch to an
                        OpenAI-compatible endpoint.
                      </>
                    )}
                  </span>
                </p>
              )}

              <div className="mt-4 flex flex-col items-center gap-4 sm:flex-row sm:items-start sm:gap-6">
                <div className="relative flex size-[112px] shrink-0 items-center justify-center">
                  {isListening && (
                    <>
                      <span className="absolute inset-0 animate-sollstice-pulse rounded-full border border-ember/40 bg-ember/10" />
                      <span className="absolute -inset-2 animate-sollstice-pulse rounded-full border border-ember/20 [animation-delay:300ms]" />
                    </>
                  )}
                  <button
                    type="button"
                    onClick={micClick}
                    disabled={(!isListening && (stream !== null || !voice.dictation_enabled || !sttReady))}
                    aria-label={isListening ? "Stop listening and keep the transcript" : "Start listening"}
                    title={
                      !voice.dictation_enabled
                        ? "Dictation is turned off"
                        : !sttReady
                          ? isCloudStt
                            ? "Set up the OpenAI-compatible speech endpoint first"
                            : "Download Local Whisper first"
                          : !isListening && stream !== null
                            ? "Wait for the current reply to finish"
                            : undefined
                    }
                    className={cn(
                      "relative flex size-[88px] items-center justify-center rounded-full border transition-all focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card disabled:cursor-not-allowed disabled:opacity-50",
                      isListening
                        ? "border-ember bg-ember text-[#1c1209] shadow-[0_0_0_6px_rgba(232,146,90,0.12)]"
                        : "border-border bg-secondary text-foreground hover:border-ember/50 hover:bg-accent",
                    )}
                  >
                    {isListening ? (
                      micBusy ? (
                        <Square className="size-6 fill-current" />
                      ) : (
                        <Loader2 className="size-7 animate-spin" />
                      )
                    ) : (
                      <Mic className="size-8" strokeWidth={1.7} />
                    )}
                  </button>
                </div>

                <div className="min-w-0 flex-1">
                  <p className="text-center font-display text-[17px] font-medium tracking-[-0.01em] sm:text-left">
                    {isListening
                      ? finalizing
                        ? "Transcribing…"
                        : isCloudStt
                          ? "Recording… tap to stop"
                          : "Listening… speak now"
                      : "Tap to talk"}
                  </p>
                  <p className="mt-1 text-center text-[12.5px] leading-relaxed text-muted-foreground sm:text-left">
                    {isCloudStt
                      ? "Records up to your maximum utterance length from the chosen microphone, then sends the clip to your configured speech endpoint."
                      : "Records on this PC, follows your speech with voice activity detection, and transcribes the full sentence offline with Whisper."}
                  </p>
                  <p className="mt-2 flex flex-wrap items-center justify-center gap-x-3 gap-y-1 font-mono text-[10.5px] text-muted-foreground/75 sm:justify-start">
                    <span className="inline-flex items-center gap-1.5">
                      <KeyRound className="size-3" /> Hold {holdLabel} anywhere
                    </span>
                    <span className="inline-flex items-center gap-1.5">
                      <Radio className="size-3" /> {continuousLabel} continuous
                    </span>
                    {voiceCapture && <span className="rounded border border-ember/30 bg-ember/10 px-1.5 py-0.5 text-ember">from the microphone</span>}
                  </p>
                </div>
              </div>

              {isListening && (
                <div className="mt-4 rounded-xl border border-ember/30 bg-ember/[0.05] px-3.5 py-3" aria-live="polite">
                  <div className="mb-1 flex items-center justify-between gap-2">
                    <span className="label-mono text-[10px] text-ember">
                      {finalizing ? "Finishing transcription" : "Live transcription"}
                    </span>
                    <span className="flex items-center gap-3">
                      {continuous && (
                        <span className="inline-flex items-center gap-1.5 font-mono text-[10px] text-success">
                          <Radio className="size-3" /> continuous conversation
                        </span>
                      )}
                      {observeOn && (
                        <span
                          className={`inline-flex items-center gap-1.5 font-mono text-[10px] ${observationPaused ? "text-warning" : "text-success"}`}
                          title={observationPaused ? "Automatic screen observation is paused" : "Sollstice is watching the screen for changes"}
                        >
                          <ScanEye className="size-3" /> {observationPaused ? "screen watch paused" : "watching screen"}
                        </span>
                      )}
                    </span>
                  </div>
                  <p className="min-h-[22px] text-[14px] leading-relaxed text-foreground">
                    {sttPartial || <span className="text-muted-foreground">Waiting for words…</span>}
                  </p>
                </div>
              )}

              {voiceError && (
                <div className="mt-4 flex items-start gap-2.5 rounded-xl border border-destructive/35 bg-destructive/8 px-3.5 py-2.5 text-[12.5px] leading-relaxed" role="alert">
                  <AlertTriangle className="mt-0.5 size-4 shrink-0 text-destructive" />
                  <p className="min-w-0 flex-1 text-muted-foreground">{voiceError}</p>
                  <button
                    type="button"
                    onClick={() => setVoiceError(null)}
                    aria-label="Dismiss voice error"
                    className="flex size-6 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
                  >
                    <X className="size-3.5" />
                  </button>
                </div>
              )}

              <div className="mt-4">
                <div className="mb-1.5 flex items-center justify-between">
                  <label htmlFor="voice-draft" className="label-mono text-[10px]">
                    Transcript
                  </label>
                  <span className="font-mono text-[10px] text-muted-foreground/70">editable before sending</span>
                </div>
                <Textarea
                  id="voice-draft"
                  value={voiceDraft}
                  onChange={(e) => setVoiceDraft(e.target.value)}
                  placeholder="Your words appear here. Tap the microphone and start speaking…"
                  rows={3}
                  className="min-h-[88px] resize-none bg-background/50 text-[14px] leading-relaxed"
                />
                <div className="mt-2.5 flex flex-wrap items-center gap-2">
                  <Button
                    type="button"
                    onClick={() => void sendVoiceDraft()}
                    disabled={!voiceDraft.trim() || !!stream}
                    className="h-9 gap-2 rounded-lg bg-ember px-3.5 text-[13px] font-semibold text-[#1c1209] hover:bg-ember/90"
                  >
                    <Send className="size-3.5" /> Send to chat
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    onClick={() => {
                      setVoiceDraft("");
                      clearVoiceCapture();
                      setVoiceError(null);
                    }}
                    disabled={!voiceDraft && !voiceError}
                    className="h-9 gap-1.5 text-xs text-muted-foreground"
                  >
                    <Trash2 className="size-3.5" /> Clear
                  </Button>
                  {stream && <span className="text-[11px] text-muted-foreground">Sollstice is still replying. You can send when it finishes.</span>}
                </div>
              </div>
            </section>

            {/* Wake word */}
            <section className="flex flex-col rounded-2xl border border-border bg-card p-5 lg:col-span-5">
              <div className="flex items-start justify-between gap-3">
                <div>
                  <p className="label-mono mb-1.5">Hands-free</p>
                  <h2 className="font-display text-[18px] font-medium tracking-[-0.015em]">Wake word</h2>
                </div>
                <Switch
                  checked={voice.wake_word_enabled}
                  onCheckedChange={(v) => {
                    if (!v && wakeActive) stopWake();
                    void patchVoice({ wake_word_enabled: v });
                  }}
                  aria-label="Enable wake word"
                />
              </div>

              <div className="mt-4">
                <label htmlFor="wake-phrase" className="label-mono mb-1.5 block text-[10px]">
                  Wake phrase
                </label>
                <Input
                  id="wake-phrase"
                  value={wakePhrase}
                  onChange={(e) => setWakePhrase(e.target.value)}
                  onBlur={() => void saveWakeWord()}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      (e.target as HTMLInputElement).blur();
                    }
                  }}
                  maxLength={40}
                  disabled={!voice.wake_word_enabled}
                  placeholder="hey sollstice"
                  className="h-9 font-mono text-[12.5px]"
                />
                <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                  Sollstice listens in short passes with your chosen microphone and opens Home with whatever follows the phrase. Saved when
                  you leave the field.
                </p>
              </div>

              <div className="mt-3 flex items-center justify-between gap-4 rounded-xl border border-border/80 bg-background/40 px-3.5 py-3">
                <div>
                  <p className="text-[12.5px] font-medium">Send the command automatically</p>
                  <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">
                    On: the words after “{wakeWord}” are sent to chat at once. Off: they wait in the chat box for you.
                  </p>
                </div>
                <Switch
                  checked={voice.wake_auto_send}
                  onCheckedChange={(v) => void patchVoice({ wake_auto_send: v })}
                  disabled={!voice.wake_word_enabled}
                  aria-label="Send wake-word commands automatically"
                />
              </div>

              <div className="mt-4 rounded-xl border border-border/80 bg-background/40 p-3.5">
                <div className="flex items-center gap-2.5">
                  <span
                    className={cn(
                      "relative flex size-8 shrink-0 items-center justify-center rounded-full border",
                      wakeActive ? "border-ember/40 bg-ember/12 text-ember" : "border-border bg-secondary text-muted-foreground",
                    )}
                  >
                    {wakeActive && <span className="absolute inset-0 animate-sollstice-pulse rounded-full bg-ember/15" />}
                    <Radio className="relative size-4" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <p className="text-[12.5px] font-medium">
                      {wakeActive ? `Listening for “${wakeWord}”…` : voice.wake_word_enabled ? "Wake listening is off" : "Wake word is disabled"}
                    </p>
                    <p className="mt-0.5 truncate font-mono text-[10.5px] text-muted-foreground">
                      {wakeLastHeard
                        ? `Last heard: “${wakeLastHeard}”`
                        : wakeActive
                          ? "Say the phrase followed by a request."
                          : isCloudStt
                            ? "Uses the OpenAI-compatible speech endpoint and your chosen microphone."
                            : "Uses Local Whisper and your chosen microphone."}
                    </p>
                  </div>
                  {wakeActive ? (
                    <Button type="button" size="sm" variant="outline" onClick={stopWake} className="h-8 shrink-0 gap-1.5 text-xs">
                      <Square className="size-3 fill-current" /> Stop
                    </Button>
                  ) : (
                    <Button
                      type="button"
                      size="sm"
                      onClick={() => void startWake()}
                      disabled={!voice.wake_word_enabled || isListening || !voice.dictation_enabled || !wakeReady}
                      title={!wakeReady ? wakeBlockReason : undefined}
                      className="h-8 shrink-0 gap-1.5 bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
                    >
                      <Mic className="size-3.5" /> Start
                    </Button>
                  )}
                </div>
                {wakeTrigger && (
                  <p className="mt-3 flex items-start gap-2 rounded-lg border border-ember/25 bg-ember/[0.06] px-2.5 py-2 text-[11.5px] leading-relaxed text-muted-foreground">
                    <AudioLines className="mt-0.5 size-3.5 shrink-0 text-ember" />
                    <span>
                      Heard at {formatClock(new Date(wakeTrigger.at).toISOString())}:{" "}
                      <span className="text-foreground">{wakeTrigger.text ? `“${wakeTrigger.text}”` : "wake word only — waiting for a request"}</span>
                    </span>
                  </p>
                )}
              </div>

              <p className="mt-3 flex items-start gap-2 text-[11px] leading-relaxed text-muted-foreground">
                <Info className="mt-0.5 size-3.5 shrink-0" />
                Wake detection checks the transcript of each listening pass, so it is not an always-on low-power keyword chip. It pauses
                while Sollstice replies or speaks, uses the microphone selected below, and with the OpenAI-compatible endpoint each pass
                leaves this PC. {!wakeReady && <span className="text-warning">{wakeBlockReason}</span>}
              </p>
            </section>
          </div>

          {/* Providers and output */}
          <section className="rounded-2xl border border-border bg-card p-5">
            <div className="mb-4 flex flex-wrap items-start justify-between gap-3">
              <div>
                <p className="label-mono mb-1.5">Providers & speech output</p>
                <h2 className="font-display text-[18px] font-medium tracking-[-0.015em]">How Sollstice listens and speaks</h2>
              </div>
              <div className="flex flex-wrap gap-1.5 font-mono text-[10px]">
                <span className={cn("inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1", localTtsOk ? "border-success/30 bg-success/8 text-success" : "border-destructive/30 bg-destructive/8 text-destructive")}>
                  {localTtsOk ? <Check className="size-3" /> : <X className="size-3" />} Local TTS
                </span>
                <span className={cn("inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1", localSttOk ? "border-success/30 bg-success/8 text-success" : "border-destructive/30 bg-destructive/8 text-destructive")}>
                  {localSttOk ? <Check className="size-3" /> : <X className="size-3" />} Local STT
                </span>
                <span className="inline-flex items-center gap-1.5 rounded-full border border-border px-2.5 py-1 text-muted-foreground">
                  {voices.length} local {voices.length === 1 ? "voice" : "voices"}
                </span>
              </div>
            </div>

            <div className="grid gap-6 md:grid-cols-2 md:divide-x md:divide-border/70">
              {/* STT settings */}
              <div className="md:pr-6">
                <SectionLabel>Speech recognition (microphone)</SectionLabel>
                <Select value={voice.stt_provider} onValueChange={(v) => void patchVoice({ stt_provider: v as VoiceSettings["stt_provider"] })}>
                  <SelectTrigger className="h-9 w-full text-[13px]" aria-label="Speech recognition provider">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="local">Local Whisper (offline, most accurate)</SelectItem>
                    <SelectItem value="openai">OpenAI-compatible endpoint (cloud)</SelectItem>
                  </SelectContent>
                </Select>
                {isCloudStt ? (
                  <div className="mt-2 space-y-2">
                    <p className="rounded-lg border border-info/25 bg-info/[0.06] px-2.5 py-2 text-[11.5px] leading-relaxed text-muted-foreground">
                      <Cloud className="mr-1.5 inline size-3.5 text-info" />
                      Recordings leave this PC and go to{" "}
                      <span className="font-mono text-foreground">{voice.openai_base_url || "your endpoint"}</span>. Uses the speech provider
                      API key saved in Windows Credential Manager and the transcription model below. Your browser asks for microphone
                      permission the first time.
                    </p>
                    {!cloudSttReady && (
                      <p className="rounded-lg border border-warning/35 bg-warning/8 px-2.5 py-2 text-[11.5px] leading-relaxed text-muted-foreground" role="alert">
                        <AlertTriangle className="mr-1.5 inline size-3.5 text-warning" />
                        The OpenAI-compatible endpoint is not ready. Save its API key under{" "}
                        <span className="text-foreground">Providers &amp; speech output → OpenAI-compatible provider</span> below, and keep the
                        base URL and STT model filled in.
                      </p>
                    )}
                  </div>
                ) : isLocalWhisper ? (
                  <div className="mt-2 space-y-3">
                    <p className="text-[11.5px] leading-relaxed text-muted-foreground">
                      Whisper runs on this PC and needs no internet. The microphone is recorded in full, silence is trimmed by voice
                      activity detection, and the complete sentence is transcribed, so words are not dropped or invented. Live text
                      appears while you speak.
                    </p>
                    <div className="rounded-xl border border-border/80 bg-background/40 p-3.5">
                      <div className="mb-2 flex items-center justify-between gap-2">
                        <p className="label-mono text-[10px]">Local Whisper engine</p>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          className="size-7"
                          onClick={() => void loadEngine()}
                          aria-label="Refresh speech engine status"
                          title="Refresh engine status"
                        >
                          <RefreshCw className="size-3.5" />
                        </Button>
                      </div>
                      <div className="mb-3">
                        <label className="label-mono mb-1.5 block text-[10px]">Recognition model</label>
                        <Select value={voice.stt_model} onValueChange={(v) => void patchVoice({ stt_model: v })}>
                          <SelectTrigger className="h-9 w-full text-[12.5px]" aria-label="Local speech recognition model">
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            {(engine?.models ?? LOCAL_STT_MODELS.map((m) => ({ ...m, installed: false, selected: m.id === voice.stt_model, size_bytes: 0 }))).map((m) => (
                              <SelectItem key={m.id} value={m.id} className="text-[12.5px]">
                                {m.label} · {m.installed ? "downloaded" : "needs download"}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                        <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                          {selectedEngineModel?.description ??
                            LOCAL_STT_MODELS.find((m) => m.id === voice.stt_model)?.description ??
                            "Large v3 Turbo gives the best accuracy for accents, noise and full sentences."}
                        </p>
                      </div>
                      {engine && (
                        <div className="mb-3 flex flex-wrap gap-1.5 font-mono text-[9.5px]">
                          <EngineChip ok={engine.engine_installed} label={engine.cuda_installed ? "Engine + NVIDIA GPU build" : "Engine (CPU)"} />
                          <EngineChip ok={engine.vad_installed} label="Voice activity helper" />
                          <EngineChip ok={!!selectedEngineModel?.installed} label="Selected model" />
                        </div>
                      )}
                      {engine?.server_running && (
                        <p className="mb-3 flex items-start gap-1.5 text-[11.5px] leading-relaxed text-success">
                          <Check className="mt-0.5 size-3.5 shrink-0" />
                          Warm server is running{engine.gpu_accelerated ? " with GPU acceleration" : " on the CPU"}. Completed sentences are transcribed on this PC.
                        </p>
                      )}
                      {engineBusy && engineProgress && engineProgress.stage !== "done" && engineProgress.stage !== "error" && (
                        <div className="mb-3">
                          <div className="mb-1 flex items-center justify-between gap-2 text-[11px] text-muted-foreground">
                            <span className="truncate">{engineProgress.label}</span>
                            <span className="font-mono text-[10px]">{engineProgress.percent}%</span>
                          </div>
                          <div className="h-1.5 w-full overflow-hidden rounded-full bg-secondary">
                            <div
                              className="h-full rounded-full bg-ember transition-[width] duration-200"
                              style={{ width: `${Math.max(2, engineProgress.percent)}%` }}
                            />
                          </div>
                          {engineProgress.total > 0 && (
                            <p className="mt-1 font-mono text-[10px] text-muted-foreground">
                              {(engineProgress.downloaded / 1_000_000).toFixed(1)} MB of {(engineProgress.total / 1_000_000).toFixed(0)} MB
                            </p>
                          )}
                        </div>
                      )}
                      {engineBusy && !engineProgress && (
                        <p className="mb-3 flex items-center gap-2 text-[11.5px] text-muted-foreground">
                          <Loader2 className="size-3.5 animate-spin" /> Checking what is already installed…
                        </p>
                      )}
                      {!engineReady && !engineBusy && (
                        <>
                          <Button
                            type="button"
                            size="sm"
                            onClick={() => void installEngine()}
                            className="h-8 gap-1.5 bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
                          >
                            <Download className="size-3.5" /> {engine?.engine_installed ? "Download speech model" : "Download speech engine"}
                          </Button>
                          <p className="mt-2 text-[11px] leading-relaxed text-muted-foreground">
                            Downloads the speech engine (plus the NVIDIA build when a graphics driver is detected), the voice activity helper and
                            the selected model once. After that it works offline. About 1.3 GB in total with the NVIDIA build.
                          </p>
                        </>
                      )}
                      {engineReady && !engineBusy && (
                        <p className="text-[11.5px] leading-relaxed text-muted-foreground">
                          Ready. The engine starts automatically on first use and stops when Sollstice quits.
                        </p>
                      )}
                      {engine?.detail && <p className="mt-2 text-[11px] leading-relaxed text-warning">{engine.detail}</p>}
                      {engineError && <p className="mt-2 text-[11.5px] leading-relaxed text-destructive">{engineError}</p>}
                      {!engineBusy && engineProgress?.stage === "error" && (
                        <p className="mt-2 text-[11.5px] leading-relaxed text-destructive">{engineProgress.label}</p>
                      )}
                      <p className="mt-3 text-[11px] leading-relaxed text-muted-foreground">
                        “Pause before finishing” and “Longest single utterance” below also apply to Whisper. The NVIDIA build is optional:
                        without a supported GPU the engine uses the CPU build automatically.
                      </p>
                    </div>
                  </div>
                ) : null}

                {/* Microphone picker and live input test */}
                <div className="mt-4 rounded-xl border border-border/80 bg-background/40 p-3.5">
                  <div className="mb-2 flex items-center justify-between gap-2">
                    <p className="label-mono text-[10px]">Microphone input</p>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      className="size-7"
                      onClick={() => void refreshMics()}
                      disabled={micRefreshing}
                      aria-label="Refresh microphone list"
                      title="Refresh microphone list"
                    >
                      {micRefreshing ? <Loader2 className="size-3.5 animate-spin" /> : <RefreshCw className="size-3.5" />}
                    </Button>
                  </div>
                  <p className="mb-2 text-[12px] leading-relaxed text-muted-foreground" aria-live="polite">
                    Current microphone: <span className="font-medium text-foreground">{currentMicText}</span>
                    {selectedMicDevice ? " · chosen for every voice input" : ""}
                  </p>
                  {audioInputs?.detail && (
                    <p className="mb-2 flex items-start gap-1.5 rounded-lg border border-warning/30 bg-warning/8 px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
                      <Info className="mt-0.5 size-3.5 shrink-0 text-warning" />
                      <span>{audioInputs.detail}</span>
                    </p>
                  )}
                  {audioInputs && audioInputs.devices.length === 0 && !audioInputs.detail && (
                    <p className="mb-2 flex items-start gap-1.5 rounded-lg border border-warning/30 bg-warning/8 px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                      <span>No microphone was found. Connect a microphone or headset, then refresh the list.</span>
                    </p>
                  )}
                  {selectedMicUnavailable && (
                    <p className="mb-2 flex items-start gap-1.5 rounded-lg border border-warning/35 bg-warning/8 px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
                      <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                      <span>
                        The saved microphone is not connected. Sollstice uses the Windows default microphone
                        {defaultMicName ? ` (${defaultMicName})` : ""} and returns to the saved one when it reconnects.
                      </span>
                    </p>
                  )}
                  <label htmlFor="voice-input-device" className="label-mono mb-1.5 block text-[10px]">
                    Input device
                  </label>
                  <Select
                    value={micSelectValue}
                    onValueChange={(v) => {
                      if (v === "__loading__" || v === "__unavailable__") return;
                      stopMicTest();
                      setMicTestError(null);
                      void patchVoice({ input_device_id: v === "__default__" ? "" : v });
                    }}
                    disabled={!audioInputs}
                  >
                    <SelectTrigger id="voice-input-device" className="h-9 w-full text-[12.5px]" aria-label="Microphone input device">
                      <SelectValue placeholder="Loading microphones…" />
                    </SelectTrigger>
                    <SelectContent>
                      {!audioInputs ? (
                        <SelectItem value="__loading__" disabled>
                          Loading microphones…
                        </SelectItem>
                      ) : (
                        <>
                          <SelectItem value="__default__">
                            {defaultMicName ? `Windows default · ${defaultMicName}` : "Windows default microphone"}
                          </SelectItem>
                          {selectedMicId && !selectedMicDevice && (
                            <SelectItem value="__unavailable__" disabled>
                              Saved microphone not connected — using Windows default
                            </SelectItem>
                          )}
                          {audioInputs.devices.map((d) => (
                            <SelectItem key={d.id} value={d.id}>
                              {d.name}
                              {d.is_default ? " · Windows default" : ""}
                            </SelectItem>
                          ))}
                        </>
                      )}
                    </SelectContent>
                  </Select>
                  <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                    Saved automatically. Sollstice uses this microphone for Local Whisper, the OpenAI-compatible endpoint, continuous
                    conversation and wake-word listening. If it disappears, Sollstice falls back to the Windows default until it returns.
                  </p>

                  <div className="mt-3 border-t border-border/60 pt-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <p className="label-mono text-[10px]">Input test</p>
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => {
                          if (micTesting || micStarting) stopMicTest();
                          else void startMicTest();
                        }}
                        disabled={isListening}
                        title={isListening ? "Stop listening before testing the microphone" : undefined}
                        className="h-8 gap-1.5 text-xs"
                      >
                        {micStarting ? (
                          <Loader2 className="size-3.5 animate-spin" />
                        ) : micTesting ? (
                          <Square className="size-3 fill-current" />
                        ) : (
                          <Mic className="size-3.5" />
                        )}
                        {micStarting ? "Starting…" : micTesting ? "Stop test" : "Test microphone"}
                      </Button>
                    </div>
                    <div className="mt-2.5 flex items-center gap-2">
                      <div
                        className="h-2 flex-1 overflow-hidden rounded-full bg-secondary"
                        role="meter"
                        aria-label="Live microphone input level"
                        aria-valuemin={0}
                        aria-valuemax={100}
                        aria-valuenow={micTesting ? Math.round(micLevel) : 0}
                      >
                        <div
                          className={cn(
                            "h-full rounded-full transition-[width] duration-100",
                            micLevel >= 92 ? "bg-destructive" : micLevel >= 10 ? "bg-success" : "bg-muted-foreground/45",
                          )}
                          style={{ width: `${micTesting ? Math.max(2, micLevel) : 0}%` }}
                        />
                      </div>
                      <span className="w-[72px] shrink-0 text-right font-mono text-[10px] text-muted-foreground">
                        {micTesting ? (micDb !== null && micDb > -75 ? `${Math.round(micDb)} dBFS` : "silent") : "not testing"}
                      </span>
                    </div>
                    {micTestError && (
                      <p className="mt-2 rounded-lg border border-destructive/35 bg-destructive/8 px-2.5 py-2 text-[11.5px] leading-relaxed text-muted-foreground" role="alert">
                        {micTestError}
                      </p>
                    )}
                    {micTesting && !micTestError && (
                      <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                        Testing <span className="font-medium text-foreground">{micTestLabel || "microphone"}</span>. Speak normally; the bar
                        should move with your voice.
                        {micTestFallback
                          ? " The selected microphone was not available in the browser capture path, so the Windows default is being tested."
                          : ""}
                      </p>
                    )}
                    <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                      The test and the level bar use the same microphone picker and browser capture path as Local Whisper, the
                      OpenAI-compatible endpoint, continuous conversation and wake-word listening. If permission is denied or no
                      microphone is found, Sollstice shows the fix here.
                    </p>
                  </div>
                </div>

                <div className="mt-4 rounded-xl border border-border/80 bg-background/40 p-3.5">
                  <p className="label-mono mb-3 text-[10px]">Voice activity detection</p>
                  <div className="space-y-3.5">
                    <div>
                      <div className="mb-2 flex items-center justify-between">
                        <label className="text-[12px] text-muted-foreground">Pause before finishing</label>
                        <span className="font-mono text-[10.5px] text-muted-foreground">{(vadSilence[0] / 1000).toFixed(2)} s</span>
                      </div>
                      <Slider
                        value={vadSilence}
                        min={300}
                        max={3000}
                        step={50}
                        onValueChange={setVadSilence}
                        onValueCommit={(v) => void patchVoice({ vad_silence_ms: v[0] ?? 1200 })}
                        aria-label="Silence before finishing a sentence"
                      />
                    </div>
                    <div>
                      <div className="mb-2 flex items-center justify-between">
                        <label className="text-[12px] text-muted-foreground">Longest single utterance</label>
                        <span className="font-mono text-[10.5px] text-muted-foreground">{vadMax[0]} s</span>
                      </div>
                      <Slider
                        value={vadMax}
                        min={4}
                        max={60}
                        step={1}
                        onValueChange={setVadMax}
                        onValueCommit={(v) => void patchVoice({ vad_max_seconds: v[0] ?? 15 })}
                        aria-label="Longest utterance in seconds"
                      />
                    </div>
                  </div>
                  <p className="mt-3 text-[11px] leading-relaxed text-muted-foreground">
                    These shape the local voice activity detection: how long a pause ends your sentence and the hard stop for one
                    utterance. The OpenAI-compatible recorder uses the length limit only.
                  </p>
                </div>
              </div>

              {/* TTS settings */}
              <div className="md:pl-6">
                <div className="mb-1.5 flex items-center justify-between gap-3">
                  <SectionLabel>Speech output (Sollstice's voice)</SectionLabel>
                  <label className="inline-flex items-center gap-2 rounded-full border border-border bg-background/40 py-1 pl-2.5 pr-1.5">
                    <span className="font-mono text-[10px] text-muted-foreground">Text-to-speech</span>
                    <Switch
                      checked={voice.tts_enabled}
                      onCheckedChange={(v) => {
                        if (!v && speaking) stopSpeaking();
                        void patchVoice({ tts_enabled: v });
                      }}
                      aria-label="Enable text-to-speech"
                      className="scale-90"
                    />
                  </label>
                </div>
                {!voice.tts_enabled && (
                  <p className="mb-2 rounded-lg border border-border/70 bg-background/40 px-2.5 py-2 text-[11.5px] leading-relaxed text-muted-foreground">
                    Text-to-speech is off. Replies stay as text, auto-speak and voice-only mode stay silent, and no Gemini requests are made.
                    Dictation keeps working independently.
                  </p>
                )}
                <Select value={voice.tts_provider} onValueChange={(v) => void patchVoice({ tts_provider: v as TtsProvider })}>
                  <SelectTrigger className="h-9 w-full text-[13px]" aria-label="Speech output provider">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="gemini">Google Gemini TTS (cloud, natural streaming speech)</SelectItem>
                    <SelectItem value="windows">Local Windows voices (offline)</SelectItem>
                    <SelectItem value="openai">OpenAI-compatible endpoint (cloud)</SelectItem>
                  </SelectContent>
                </Select>

                {isWindowsTts && (
                  <>
                    <div className="mt-3 grid grid-cols-[1fr_auto] items-end gap-2">
                      <div className="min-w-0">
                        <label className="label-mono mb-1.5 block text-[10px]">Installed voice</label>
                        <Select
                          value={voice.voice_name && voices.some((v) => v.name === voice.voice_name) ? voice.voice_name : "default"}
                          onValueChange={(v) => void patchVoice({ voice_name: v === "default" ? "" : v })}
                        >
                          <SelectTrigger className="h-9 w-full text-[12.5px]" aria-label="Installed voice">
                            <SelectValue placeholder="System default" />
                          </SelectTrigger>
                          <SelectContent>
                            <SelectItem value="default">System default voice</SelectItem>
                            {voices.map((v) => (
                              <SelectItem key={v.name} value={v.name}>
                                {v.name} {v.culture ? `· ${v.culture}` : ""} {v.gender ? `· ${v.gender.toLowerCase()}` : ""}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      </div>
                      <Button type="button" variant="outline" size="icon" className="size-9" onClick={() => void refreshVoiceStatus()} aria-label="Refresh voice list" title="Refresh installed voices">
                        <RefreshCw className="size-3.5" />
                      </Button>
                    </div>
                    <div className="mt-3">
                      <div className="mb-2 flex items-center justify-between">
                        <label className="label-mono text-[10px]">Rate</label>
                        <span className="font-mono text-[10.5px] text-muted-foreground">{rate[0] > 0 ? `+${rate[0]}` : rate[0]}</span>
                      </div>
                      <Slider
                        value={rate}
                        min={-10}
                        max={10}
                        step={1}
                        onValueChange={setRate}
                        onValueCommit={(v) => void patchVoice({ rate: v[0] ?? 0 })}
                        aria-label="Speech rate"
                      />
                    </div>
                    {!localTtsOk && (
                      <p className="mt-2 text-[11.5px] leading-relaxed text-warning">
                        Windows voices are not available here. Switch to Gemini or the OpenAI-compatible provider, or use text chat.
                      </p>
                    )}
                  </>
                )}

                {isGemini && (
                  <>
                    <div className="mt-3 grid gap-3 sm:grid-cols-2">
                      <div className="sm:col-span-2">
                        <label className="label-mono mb-1.5 block text-[10px]">Gemini TTS model</label>
                        <Select value={geminiModel} onValueChange={(v) => void patchVoice({ gemini_model: v })}>
                          <SelectTrigger className="h-9 w-full text-[12.5px]" aria-label="Gemini TTS model">
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            {GEMINI_MODELS.map((m) => (
                              <SelectItem key={m.id} value={m.id} className="text-[12.5px]">
                                {m.label}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      </div>
                      <div>
                        <label className="label-mono mb-1.5 block text-[10px]">Voice</label>
                        <Select value={geminiVoice} onValueChange={(v) => void patchVoice({ gemini_voice: v })}>
                          <SelectTrigger className="h-9 w-full text-[12.5px]" aria-label="Gemini voice">
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent className="max-h-[280px]">
                            {GEMINI_VOICES.map((v) => (
                              <SelectItem key={v.name} value={v.name} className="text-[12.5px]">
                                {v.name} · {v.style}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      </div>
                      <div>
                        <label htmlFor="gemini-style" className="label-mono mb-1.5 block text-[10px]">
                          Style hint (optional)
                        </label>
                        <Input
                          id="gemini-style"
                          value={styleDraft}
                          onChange={(e) => setStyleDraft(e.target.value)}
                          onBlur={() => {
                            const cleaned = styleDraft.trim();
                            if (cleaned !== voice.gemini_style) void patchVoice({ gemini_style: cleaned });
                          }}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              e.preventDefault();
                              e.currentTarget.blur();
                            }
                          }}
                          placeholder="e.g. calm and friendly, like a patient tutor"
                          maxLength={160}
                          className="h-9 text-[12.5px]"
                        />
                      </div>
                    </div>
                    <p className="mt-2 rounded-lg border border-info/25 bg-info/[0.06] px-2.5 py-2 text-[11.5px] leading-relaxed text-muted-foreground">
                      <Cloud className="mr-1.5 inline size-3.5 text-info" />
                      Reply text goes from this PC to Google's Gemini API using your key. Audio streams back in chunks and starts playing
                      before the whole answer is generated, so replies feel quick and can be interrupted at any moment. Every request also
                      asks for clear, natural delivery and accurate technical terms; the style hint only colours that baseline.
                    </p>
                  </>
                )}

                {isCloudTts && (
                  <div className="mt-3 grid gap-3 sm:grid-cols-2">
                    <div>
                      <div className="mb-2 flex items-center justify-between">
                        <label className="label-mono text-[10px]">Speaking speed</label>
                        <span className="font-mono text-[10.5px] text-muted-foreground">{speed[0].toFixed(2)}×</span>
                      </div>
                      <Slider
                        value={speed}
                        min={0.5}
                        max={2}
                        step={0.05}
                        onValueChange={setSpeed}
                        onValueCommit={(v) => void patchVoice({ speed: Math.round((v[0] ?? 1) * 100) / 100 })}
                        aria-label="Speaking speed"
                      />
                    </div>
                    <p className="text-[11px] leading-relaxed text-muted-foreground sm:col-span-2">
                      Speed changes playback rate (and nudges Gemini's delivery with a pace hint when you go below 0.85× or above 1.25×).
                      Use the Volume control under Speakers and headphones below for every text-to-speech provider.
                    </p>
                  </div>
                )}
              </div>
            </div>

            {/* Speakers and headphones: shared output routing and volume for every TTS provider */}
            <div className="mt-5 rounded-xl border border-border/80 bg-background/40 p-4">
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Volume2 className="size-3.5 text-ember" />
                  <h3 className="label-mono text-[10px]">Speakers and headphones (speech output)</h3>
                </div>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => void refreshSpeakers()}
                  disabled={speakerRefreshing}
                  className="h-8 gap-1.5 text-xs"
                >
                  {speakerRefreshing ? <Loader2 className="size-3.5 animate-spin" /> : <RefreshCw className="size-3.5" />}
                  Refresh speakers
                </Button>
              </div>
              <p className="mb-2 text-[12px] leading-relaxed text-muted-foreground" aria-live="polite">
                Current output: <span className="font-medium text-foreground">{currentSpeakerText}</span>
                {" · "}used by Gemini, the OpenAI-compatible provider and Local Windows voices
              </p>
              {audioOutputs?.detail && (
                <p className="mb-2 flex items-start gap-1.5 rounded-lg border border-warning/30 bg-warning/8 px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
                  <Info className="mt-0.5 size-3.5 shrink-0 text-warning" />
                  <span>{audioOutputs.detail}</span>
                </p>
              )}
              {audioOutputs && audioOutputs.devices.length === 0 && !audioOutputs.detail && (
                <p className="mb-2 flex items-start gap-1.5 rounded-lg border border-warning/30 bg-warning/8 px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
                  <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                  <span>No speakers or headphones were found. Connect an output device, then refresh the list.</span>
                </p>
              )}
              {selectedSpeakerUnavailable && (
                <p className="mb-2 flex items-start gap-1.5 rounded-lg border border-warning/35 bg-warning/8 px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
                  <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
                  <span>
                    The saved output device is not connected. Sollstice plays speech through the Windows default output
                    {defaultSpeakerName ? ` (${defaultSpeakerName})` : ""} and returns to the saved device when it reconnects.
                  </span>
                </p>
              )}
              <div className="grid gap-4 md:grid-cols-[1fr_260px] md:items-end">
                <div>
                  <label htmlFor="voice-output-device" className="label-mono mb-1.5 block text-[10px]">
                    Output device
                  </label>
                  <Select
                    value={speakerSelectValue}
                    onValueChange={(v) => {
                      if (v === "__loading__" || v === "__unavailable__") return;
                      void patchVoice({ output_device_id: v === "__default__" ? "" : v });
                    }}
                    disabled={!audioOutputs}
                  >
                    <SelectTrigger id="voice-output-device" className="h-9 w-full text-[12.5px]" aria-label="Speech output device">
                      <SelectValue placeholder="Loading speakers…" />
                    </SelectTrigger>
                    <SelectContent>
                      {!audioOutputs ? (
                        <SelectItem value="__loading__" disabled>
                          Loading speakers…
                        </SelectItem>
                      ) : (
                        <>
                          <SelectItem value="__default__">
                            {defaultSpeakerName ? `Windows default · ${defaultSpeakerName}` : "Windows default output"}
                          </SelectItem>
                          {selectedSpeakerId && !selectedSpeakerDevice && (
                            <SelectItem value="__unavailable__" disabled>
                              Saved output not connected — using Windows default
                            </SelectItem>
                          )}
                          {audioOutputs.devices.map((d) => (
                            <SelectItem key={d.id} value={d.id}>
                              {d.name}
                              {d.is_default ? " · Windows default" : ""}
                            </SelectItem>
                          ))}
                        </>
                      )}
                    </SelectContent>
                  </Select>
                  <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                    Saved automatically and applied before every spoken reply, Test voice, auto-speak utterance and continuous reply. If the
                    chosen device disappears, Sollstice falls back to the Windows default output until it returns.
                  </p>
                </div>
                <div>
                  <div className="mb-2 flex items-center justify-between">
                    <label className="label-mono text-[10px]">Output volume</label>
                    <span className="font-mono text-[10.5px] text-muted-foreground">{volume[0]}%</span>
                  </div>
                  <Slider
                    value={volume}
                    min={0}
                    max={100}
                    step={5}
                    onValueChange={setVolume}
                    onValueCommit={(v) => void patchVoice({ volume: v[0] ?? 100 })}
                    aria-label="Speech volume"
                  />
                  <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
                    Applies to the speech signal only; it never changes the Windows system volume.
                  </p>
                </div>
              </div>
            </div>

            {/* Gemini TTS key (Credential Manager) */}
            <div className={cn("mt-5 rounded-xl border p-4", isGemini ? "border-ember/35 bg-ember/[0.04]" : "border-border/80 bg-background/40")}>
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Sparkles className="size-3.5 text-ember" />
                  <h3 className="label-mono text-[10px]">Google Gemini TTS</h3>
                  {isGemini && (
                    <span className="rounded-full border border-ember/30 bg-ember/10 px-2 py-0.5 font-mono text-[9.5px] text-ember">selected provider</span>
                  )}
                </div>
                <span className="text-[11px] text-muted-foreground">
                  {geminiStatus?.configured ? `Key saved · ${geminiStatus.hint ?? "••••"}` : "No key saved yet"}
                </span>
              </div>

              {geminiStatus?.configured ? (
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-success/25 bg-success/[0.06] px-3 py-2.5">
                  <p className="flex items-start gap-2 text-[12px] leading-relaxed text-muted-foreground">
                    <ShieldCheck className="mt-0.5 size-3.5 shrink-0 text-success" />
                    <span>
                      Your Gemini API key is stored in <span className="text-foreground">Windows Credential Manager</span> as the separate
                      credential “Sollstice:gemini_api_key”. Only the last four characters are shown here. It is never written to settings.json,
                      chats or exports.
                    </span>
                  </p>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => void removeGeminiKey()}
                    disabled={geminiBusy}
                    className="h-8 shrink-0 gap-1.5 border-destructive/35 text-xs text-destructive hover:bg-destructive/10 hover:text-destructive"
                  >
                    {geminiBusy ? <Loader2 className="size-3.5 animate-spin" /> : <Trash2 className="size-3.5" />}
                    Remove key
                  </Button>
                </div>
              ) : (
                <p className="text-[12px] leading-relaxed text-muted-foreground">
                  Create an API key in Google AI Studio at{" "}
                  <span className="font-mono text-foreground">aistudio.google.com/api-keys</span>, then paste it here. Sollstice uses the
                  current Gemini 3.8 TTS models over the v1beta API; the shut-down Gemini 2.5 preview TTS models are not used.
                </p>
              )}

              <div className="mt-3 grid gap-2 sm:grid-cols-[1fr_auto_auto] sm:items-center">
                <div className="relative">
                  <Input
                    type={showGeminiKey ? "text" : "password"}
                    value={geminiKeyInput}
                    onChange={(e) => {
                      setGeminiKeyInput(e.target.value);
                      setGeminiKeyError(null);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !geminiBusy) {
                        e.preventDefault();
                        void saveGeminiKey();
                      }
                    }}
                    placeholder={geminiStatus?.configured ? "Paste a new key to replace the saved one" : "Paste your Gemini API key (AIza…)"}
                    aria-label="Gemini API key"
                    autoComplete="off"
                    spellCheck={false}
                    className="h-9 pr-9 font-mono text-xs"
                  />
                  <button
                    type="button"
                    onClick={() => setShowGeminiKey((v) => !v)}
                    aria-label={showGeminiKey ? "Hide Gemini API key" : "Show Gemini API key"}
                    className="absolute right-2 top-1/2 flex size-6 -translate-y-1/2 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
                  >
                    {showGeminiKey ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
                  </button>
                </div>
                <Button
                  type="button"
                  onClick={() => void saveGeminiKey()}
                  disabled={geminiBusy || !geminiKeyInput.trim()}
                  className="h-9 gap-1.5 bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
                >
                  {geminiBusy ? <Loader2 className="size-3.5 animate-spin" /> : <KeyRound className="size-3.5" />}
                  {geminiStatus?.configured ? "Replace key" : "Save key securely"}
                </Button>
                <p className="text-[11px] leading-relaxed text-muted-foreground sm:col-span-3">
                  Saving writes the key straight to Windows Credential Manager through Sollstice's Rust backend. The field clears after saving
                  and the full key is never shown again.
                </p>
              </div>
              {geminiKeyError && (
                <p className="mt-2 flex items-start gap-1.5 text-[11.5px] leading-relaxed text-destructive" role="alert">
                  <AlertTriangle className="mt-0.5 size-3.5 shrink-0" /> {geminiKeyError}
                </p>
              )}
            </div>

            {/* OpenAI-compatible credentials */}
            <div className="mt-4 rounded-xl border border-border/80 bg-background/40 p-4">
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <KeyRound className="size-3.5 text-ember" />
                  <h3 className="label-mono text-[10px]">OpenAI-compatible provider (endpoint)</h3>
                </div>
                <span className="text-[11px] text-muted-foreground">Used when an OpenAI-compatible provider is selected above.</span>
              </div>
              <div className="mb-4 rounded-lg border border-border/70 bg-background/50 p-3">
                <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                  <label htmlFor="voice-key" className="label-mono block text-[10px]">
                    API key (Windows Credential Manager)
                  </label>
                  <span className="text-[11px] text-muted-foreground" aria-live="polite">
                    {!openaiStatus
                      ? "Checking saved key…"
                      : openaiStatus.configured
                        ? `Key saved${openaiStatus.hint ? ` · ${openaiStatus.hint}` : ""}`
                        : "No key saved"}
                  </span>
                </div>
                <div className="flex flex-col gap-2 sm:flex-row">
                  <div className="relative flex-1">
                    <Input
                      id="voice-key"
                      type={showOpenaiKey ? "text" : "password"}
                      value={openaiKeyInput}
                      onChange={(e) => setOpenaiKeyInput(e.target.value)}
                      placeholder={openaiStatus?.configured ? "Paste a new key to replace the saved key" : "sk-…"}
                      autoComplete="off"
                      spellCheck={false}
                      className="h-9 pr-9 font-mono text-xs"
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          void saveOpenaiKey();
                        }
                      }}
                    />
                    <button
                      type="button"
                      onClick={() => setShowOpenaiKey((v) => !v)}
                      aria-label={showOpenaiKey ? "Hide API key" : "Show API key"}
                      className="absolute right-2 top-1/2 flex size-6 -translate-y-1/2 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
                    >
                      {showOpenaiKey ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
                    </button>
                  </div>
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => void saveOpenaiKey()}
                    disabled={openaiBusy || !openaiKeyInput.trim()}
                    className="h-9 shrink-0 gap-1.5 text-xs"
                  >
                    {openaiBusy ? <Loader2 className="size-3.5 animate-spin" /> : <ShieldCheck className="size-3.5" />}
                    {openaiStatus?.configured ? "Replace key" : "Save key"}
                  </Button>
                  {openaiStatus?.configured && (
                    <Button
                      type="button"
                      variant="ghost"
                      onClick={() => void removeOpenaiKey()}
                      disabled={openaiBusy}
                      className="h-9 shrink-0 text-xs text-muted-foreground hover:text-destructive"
                    >
                      Remove key
                    </Button>
                  )}
                </div>
                {openaiKeyError && (
                  <p className="mt-1.5 text-[11.5px] leading-relaxed text-destructive" role="alert">
                    {openaiKeyError}
                  </p>
                )}
              </div>
              <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
                <div className="sm:col-span-2">
                  <label htmlFor="voice-base" className="label-mono mb-1.5 block text-[10px]">Base URL</label>
                  <Input
                    id="voice-base"
                    value={baseUrl}
                    onChange={(e) => setBaseUrl(e.target.value)}
                    placeholder="https://api.openai.com/v1"
                    spellCheck={false}
                    className="h-9 font-mono text-xs"
                  />
                </div>
                <div>
                  <label htmlFor="voice-tts-model" className="label-mono mb-1.5 block text-[10px]">TTS model</label>
                  <Input id="voice-tts-model" value={ttsModel} onChange={(e) => setTtsModel(e.target.value)} spellCheck={false} className="h-9 font-mono text-xs" />
                </div>
                <div>
                  <label htmlFor="voice-tts-voice" className="label-mono mb-1.5 block text-[10px]">TTS voice</label>
                  <Input
                    id="voice-tts-voice"
                    list="voice-tts-voice-list"
                    value={ttsVoice}
                    onChange={(e) => setTtsVoice(e.target.value)}
                    spellCheck={false}
                    className="h-9 font-mono text-xs"
                  />
                  <datalist id="voice-tts-voice-list">
                    {OPENAI_VOICES.map((v) => (
                      <option key={v} value={v} />
                    ))}
                  </datalist>
                </div>
                <div>
                  <label htmlFor="voice-stt-model" className="label-mono mb-1.5 block text-[10px]">STT model</label>
                  <Input id="voice-stt-model" value={sttModel} onChange={(e) => setSttModel(e.target.value)} spellCheck={false} className="h-9 font-mono text-xs" />
                </div>
                <div className="flex items-end">
                  <Button
                    type="button"
                    onClick={() => void saveProviders()}
                    disabled={!needsProviderSave || savingProviders}
                    className="h-9 w-full gap-1.5 bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
                  >
                    {savingProviders ? <Loader2 className="size-3.5 animate-spin" /> : <Check className="size-3.5" />}
                    {needsProviderSave ? "Save provider settings" : "Saved"}
                  </Button>
                </div>
              </div>
              <p className="mt-3 flex items-start gap-2 text-[11px] leading-relaxed text-muted-foreground">
                <ShieldCheck className="mt-0.5 size-3.5 shrink-0 text-success" />
                The API key is stored only in Windows Credential Manager, like the Gemini key above. It is never written to settings.json,
                chats, memories, logs, action logs or exports, and only the last 4 characters are shown here. The base URL, models and voice
                are saved in local settings.
              </p>
            </div>

            {/* Test voice & auto speak */}
            <div className="mt-5 grid gap-4 lg:grid-cols-[1fr_260px]">
              <div>
                <label htmlFor="voice-test" className="label-mono mb-1.5 block text-[10px]">
                  Test the voice
                </label>
                <Textarea
                  id="voice-test"
                  value={testText}
                  onChange={(e) => setTestText(e.target.value)}
                  rows={2}
                  className="min-h-[62px] resize-none bg-background/50 text-[13px] leading-relaxed"
                />
                {testBlockReason && <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">{testBlockReason}</p>}
                {speechError && <p className="mt-1.5 text-[11.5px] leading-relaxed text-destructive">{speechError}</p>}
                {!speaking && speechState === "ended" && !speechError && (
                  <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">Playback finished.</p>
                )}
                {!speaking && speechState === "interrupted" && !speechError && (
                  <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">Playback stopped.</p>
                )}
              </div>
              <div className="flex flex-col justify-end gap-2">
                <Button
                  type="button"
                  onClick={() => void speakText(testText)}
                  disabled={testDisabled}
                  className="h-9 w-full gap-2 rounded-lg bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
                >
                  {speaking ? <Loader2 className="size-3.5 animate-spin" /> : <Volume2 className="size-4" />}
                  {speaking ? "Speaking…" : voice.tts_provider === "gemini" ? "Speak with Gemini" : "Speak test phrase"}
                </Button>
                <Button type="button" variant="outline" onClick={stopSpeaking} disabled={!speaking} className="h-9 w-full gap-2 text-xs">
                  <VolumeX className="size-3.5" /> Stop speaking ({interruptLabel})
                </Button>
              </div>
            </div>

            <div className="mt-4 grid gap-2.5">
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border/80 bg-background/40 px-3.5 py-3">
                <div>
                  <p className="text-[12.5px] font-medium">Speak every reply automatically</p>
                  <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">
                    When on, Sollstice reads each finished answer aloud. Interrupt at any time with the stop button, {interruptLabel}, or by
                    holding {holdLabel} to talk.
                  </p>
                </div>
                <Switch
                  checked={voice.auto_speak}
                  onCheckedChange={(v) => void patchVoice({ auto_speak: v })}
                  disabled={!voice.tts_enabled}
                  aria-label="Speak replies automatically"
                />
              </div>
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border/80 bg-background/40 px-3.5 py-3">
                <div>
                  <p className="text-[12.5px] font-medium">Voice-only conversation mode</p>
                  <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">
                    Keeps spoken replies on even when auto-speak is off, and pairs with continuous conversation ({continuousLabel}) for a
                    hands-free voice chat. If text-to-speech is off, replies stay written on the island. Toggle the microphone with{" "}
                    {toggleMicLabel}.
                  </p>
                </div>
                <Switch
                  checked={voice.voice_only_mode}
                  onCheckedChange={(v) => void patchVoice({ voice_only_mode: v })}
                  aria-label="Voice-only conversation mode"
                />
              </div>
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}
