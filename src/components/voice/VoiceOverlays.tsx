import { AudioLines, Mic, Send, X } from "lucide-react";
import { useStore } from "@/store";
import { prettyShortcut } from "@/lib/format";
import { Button } from "@/components/ui/button";

/** Floating panel shown when the Voice page microphone button leaves an editable transcript outside the Voice page. Hold-to-talk and continuous conversation send automatically through the Dynamic Island. */
export function PushToTalkPanel() {
  const voiceCapture = useStore((s) => s.voiceCapture);
  const voiceDraft = useStore((s) => s.voiceDraft);
  const page = useStore((s) => s.page);
  const setVoiceDraft = useStore((s) => s.setVoiceDraft);
  const clearVoiceCapture = useStore((s) => s.clearVoiceCapture);
  const sendVoiceDraft = useStore((s) => s.sendVoiceDraft);
  const stream = useStore((s) => s.stream);
  const shortcut = useStore((s) => s.settings?.shortcuts.hold_to_talk ?? "Ctrl+Alt");

  if (!voiceCapture || page === "voice") return null;

  const dismiss = () => {
    clearVoiceCapture();
    setVoiceDraft("");
  };

  return (
    <div className="fixed bottom-5 right-5 z-[70] w-[min(370px,calc(100vw-2rem))] animate-sollstice-rise rounded-2xl border border-border bg-card p-3.5 shadow-2xl">
      <div className="mb-2 flex items-center gap-2">
        <span className="flex size-6 items-center justify-center rounded-md bg-ember/12 text-ember">
          <AudioLines className="size-3.5" />
        </span>
        <span className="label-mono text-[10px]">Voice captured</span>
        <span className="ml-auto font-mono text-[10px] text-muted-foreground/70">{prettyShortcut(shortcut)}</span>
        <button
          type="button"
          onClick={dismiss}
          aria-label="Dismiss voice capture"
          className="flex size-6 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
        >
          <X className="size-3.5" />
        </button>
      </div>
      <textarea
        value={voiceDraft}
        onChange={(e) => setVoiceDraft(e.target.value)}
        rows={2}
        aria-label="Recognised speech"
        className="scrollbar-thin w-full resize-none rounded-lg border border-border bg-background px-2.5 py-2 text-[13px] leading-relaxed text-foreground outline-none focus:border-ember/50"
      />
      <div className="mt-2.5 flex items-center justify-between gap-2">
        {!voiceCapture.text || !voiceDraft.trim() ? (
          <span className="text-[11px] text-muted-foreground">The recording was empty. Try again.</span>
        ) : (
          <span className="truncate text-[11px] text-muted-foreground">Edit the text, then send it to Sollstice.</span>
        )}
        <Button
          type="button"
          size="sm"
          disabled={!voiceDraft.trim() || !!stream}
          onClick={() => void sendVoiceDraft()}
          className="h-8 shrink-0 gap-1.5 rounded-lg bg-ember text-[12px] font-semibold text-[#1c1209] hover:bg-ember/90"
        >
          <Send className="size-3" /> Send to chat
        </Button>
      </div>
    </div>
  );
}

/** Small pill shown when the global shortcut starts listening outside the Voice page. */
export function ListeningPill() {
  const isListening = useStore((s) => s.isListening);
  const page = useStore((s) => s.page);
  const provider = useStore((s) => s.settings?.voice.stt_provider ?? "windows");
  if (!isListening || page === "voice") return null;
  return (
    <div
      role="status"
      aria-live="polite"
      className="fixed bottom-6 left-1/2 z-[75] flex -translate-x-1/2 animate-sollstice-rise items-center gap-2.5 rounded-full border border-ember/35 bg-card px-4 py-2.5 text-[13px] text-foreground shadow-2xl"
    >
      <span className="relative flex size-6 items-center justify-center rounded-full bg-ember/15 text-ember">
        <span className="absolute inset-0 animate-sollstice-pulse rounded-full bg-ember/20" />
        <Mic className="relative size-3.5" />
      </span>
      <span className="font-medium">Listening…</span>
      <span className="text-xs text-muted-foreground">
        {provider === "windows" ? "Speak now. Sollstice stops when you pause." : "Speak now, then wait for the transcription."}
      </span>
    </div>
  );
}
