import type { ComponentType } from "react";
import { Bot, Cloud, Cpu, Mic, Volume2 } from "lucide-react";
import { useStore } from "@/store";
import { cn } from "@/lib/utils";

const STT_LABELS: Record<string, string> = {
  "large-v3-turbo": "Whisper Large v3 Turbo",
  small: "Whisper Small",
};

const GEMINI_TTS_LABELS: Record<string, string> = {
  "gemini-3.8-flash-tts": "Gemini 3.8 Flash TTS",
  "gemini-3.8-flash-lite-tts": "Gemini 3.8 Flash-Lite TTS",
};

const FALLBACK_MODELS: { id: string; label: string }[] = [
  { id: "large-v3-turbo", label: "Whisper Large v3 Turbo" },
  { id: "small", label: "Whisper Small" },
];

/** Friendly name for a local Whisper model id. */
export function sttModelLabel(id: string): string {
  return STT_LABELS[id] ?? FALLBACK_MODELS.find((m) => m.id === id)?.label ?? id;
}

/** Friendly name for a Gemini TTS model id. */
export function geminiTtsLabel(id: string): string {
  return GEMINI_TTS_LABELS[id] ?? id;
}

interface ModelRow {
  role: string;
  icon: ComponentType<{ className?: string }>;
  model: string;
  where: string;
  local: boolean;
  note?: string;
}

/**
 * The three models that are active right now: speech recognition, speech
 * output and the chat model. They are configured separately and each row says
 * whether it runs on this PC or through a cloud service.
 */
export function ActiveModelsCard({ className }: { className?: string }) {
  const settings = useStore((s) => s.settings);
  const ollama = useStore((s) => s.ollama);
  if (!settings) return null;
  const v = settings.voice;
  const ai = settings.ai;

  let stt: ModelRow;
  if (v.stt_provider === "openai") {
    stt = {
      role: "Speech recognition",
      icon: Mic,
      model: v.openai_stt_model || "whisper-1",
      where: "Cloud · OpenAI-compatible endpoint",
      local: false,
    };
  } else if (v.stt_provider === "local") {
    stt = {
      role: "Speech recognition",
      icon: Mic,
      model: sttModelLabel(v.stt_model),
      where: "Local · Whisper on this PC (offline)",
      local: true,
    };
  } else {
    stt = {
      role: "Speech recognition",
      icon: Mic,
      model: "Windows Speech recogniser",
      where: "Local · System.Speech on this PC (offline)",
      local: true,
    };
  }

  let tts: ModelRow;
  if (v.tts_provider === "gemini") {
    tts = {
      role: "Speech output",
      icon: Volume2,
      model: `${geminiTtsLabel(v.gemini_model)} · ${v.gemini_voice || "Kore"}`,
      where: "Cloud · Google Gemini API",
      local: false,
    };
  } else if (v.tts_provider === "openai") {
    tts = {
      role: "Speech output",
      icon: Volume2,
      model: `${v.openai_tts_model || "gpt-4o-mini-tts"} · ${v.openai_tts_voice || "alloy"}`,
      where: "Cloud · OpenAI-compatible endpoint",
      local: false,
    };
  } else {
    tts = {
      role: "Speech output",
      icon: Volume2,
      model: v.voice_name || "System default Windows voice",
      where: "Local · Windows voices on this PC (offline)",
      local: true,
    };
  }
  if (!v.tts_enabled) {
    tts.note = "Turned off · replies stay as text";
  }

  let chat: ModelRow;
  if (ai.provider === "openai") {
    chat = {
      role: "AI conversation",
      icon: Bot,
      model: ai.cloud_model || "Cloud model",
      where: "Cloud · OpenAI-compatible endpoint",
      local: false,
    };
  } else {
    const offline = !!ollama && !ollama.connected;
    chat = {
      role: "AI conversation",
      icon: Bot,
      model: ai.model || "No model selected",
      where: offline ? "Local · Ollama on this PC (offline)" : "Local · Ollama on this PC",
      local: true,
      note: offline
        ? ollama?.error
          ? `Ollama is not reachable: ${ollama.error}`
          : "Ollama is not reachable. Start Ollama or check the URL in Settings."
        : undefined,
    };
  }

  const rows = [stt, tts, chat];

  return (
    <section className={cn("rounded-2xl border border-border bg-card p-5", className)}>
      <div className="mb-3">
        <p className="label-mono mb-1.5">Active models</p>
        <h2 className="font-display text-[16px] font-medium tracking-[-0.01em]">What Sollstice is using right now</h2>
        <p className="mt-1 text-[12px] leading-relaxed text-muted-foreground">
          Speech recognition, speech output and AI conversation are configured separately. Each model runs either on this
          PC or through a cloud service.
        </p>
      </div>
      <div className="grid gap-2.5 md:grid-cols-3">
        {rows.map((row) => {
          const Icon = row.icon;
          return (
            <div key={row.role} className="rounded-xl border border-border/70 bg-background/40 px-3.5 py-3">
              <div className="flex items-center justify-between gap-2">
                <span className="flex items-center gap-2 font-mono text-[10px] uppercase tracking-[0.06em] text-muted-foreground">
                  <Icon className="size-3.5 text-ember" /> {row.role}
                </span>
                <span
                  className={cn(
                    "inline-flex shrink-0 items-center gap-1 rounded-full border px-2 py-0.5 font-mono text-[9px] uppercase tracking-[0.05em]",
                    row.local ? "border-success/35 bg-success/8 text-success" : "border-info/35 bg-info/10 text-info",
                  )}
                >
                  {row.local ? <Cpu className="size-2.5" /> : <Cloud className="size-2.5" />}
                  {row.local ? "Local" : "Cloud"}
                </span>
              </div>
              <p className="mt-2 break-words text-[13px] font-medium text-foreground">{row.model}</p>
              <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">{row.where}</p>
              {row.note && <p className="mt-1 text-[11px] leading-relaxed text-warning">{row.note}</p>}
            </div>
          );
        })}
      </div>
    </section>
  );
}
