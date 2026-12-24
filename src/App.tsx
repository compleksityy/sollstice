import { useEffect } from "react";
import { AlertTriangle, Loader2, RotateCw } from "lucide-react";
import { useStore } from "@/store";
import { isTauri } from "@/lib/api";
import { useShortcuts } from "@/hooks/useShortcuts";
import { TooltipProvider } from "@/components/ui/tooltip";
import { TitleBar } from "@/components/layout/TitleBar";
import { Sidebar } from "@/components/layout/Sidebar";
import { RuntimeGate } from "@/components/layout/RuntimeGate";
import { Onboarding } from "@/components/Onboarding";
import { CommandPalette } from "@/components/CommandPalette";
import { ApprovalDialog } from "@/components/ApprovalDialog";
import { Toast } from "@/components/Toast";
import { ListeningPill, PushToTalkPanel } from "@/components/voice/VoiceOverlays";
import { HomePage } from "@/pages/HomePage";
import { ComputerPage } from "@/pages/ComputerPage";
import { MemoryPage } from "@/pages/MemoryPage";
import { VoicePage } from "@/pages/VoicePage";
import { PluginsPage } from "@/pages/PluginsPage";
import { SettingsPage } from "@/pages/SettingsPage";
import { Button } from "@/components/ui/button";

function Splash({ error }: { error?: string | null }) {
  if (error) {
    return (
      <div className="flex h-full items-center justify-center bg-background p-8 text-foreground">
        <div className="w-full max-w-lg rounded-2xl border border-border bg-card p-7">
          <span className="mb-4 flex size-10 items-center justify-center rounded-xl border border-destructive/35 bg-destructive/10 text-destructive">
            <AlertTriangle className="size-5" />
          </span>
          <p className="label-mono mb-2">Startup problem</p>
          <h1 className="font-display text-[24px] font-semibold tracking-[-0.025em]">Sollstice could not start.</h1>
          <p className="mt-2 text-sm leading-relaxed text-muted-foreground">
            The local engine did not answer when the window opened. This is usually a permissions problem with the app data
            folder. Close any other copy of Sollstice, check that the folder is writable, then reload.
          </p>
          <pre className="scrollbar-thin mt-4 max-h-[160px] overflow-auto whitespace-pre-wrap rounded-xl border border-border bg-background/60 p-3.5 font-mono text-[11.5px] leading-relaxed text-muted-foreground">
            {error}
          </pre>
          <Button type="button" onClick={() => window.location.reload()} className="mt-4 gap-2 bg-ember font-semibold text-[#1c1209] hover:bg-ember/90">
            <RotateCw className="size-4" /> Reload Sollstice
          </Button>
        </div>
      </div>
    );
  }
  return (
    <div className="flex h-full flex-col items-center justify-center gap-4 bg-background text-foreground">
      <img src="/brand/sollstice-mark-tile.svg" alt="Sollstice" className="size-16 rounded-[20px] border border-border/80" />
      <div className="flex items-center gap-2 font-mono text-[11px] tracking-wide text-muted-foreground">
        <Loader2 className="size-3.5 animate-spin text-ember" /> Starting your local assistant…
      </div>
    </div>
  );
}

export default function App() {
  const init = useStore((s) => s.init);
  const ready = useStore((s) => s.ready);
  const initError = useStore((s) => s.initError);
  const settings = useStore((s) => s.settings);
  const page = useStore((s) => s.page);
  const sidebarOpen = useStore((s) => s.sidebarOpen);

  useShortcuts();

  useEffect(() => {
    void init();
  }, [init]);

  if (!isTauri()) {
    return (
      <div className="h-full bg-background text-foreground">
        <RuntimeGate />
      </div>
    );
  }

  if (!ready || !settings) return <Splash error={ready ? initError : null} />;

  const showOnboarding = !settings.general.onboarding_complete;

  return (
    <TooltipProvider delayDuration={280}>
      <div className="flex h-full flex-col overflow-hidden bg-background text-foreground">
        <TitleBar />
        <div className="relative flex min-h-0 flex-1 overflow-hidden">
          {sidebarOpen && <Sidebar />}
          <main className="relative min-w-0 flex-1 overflow-hidden bg-background" aria-label="Sollstice workspace">
            {page === "home" && <HomePage />}
            {page === "computer" && <ComputerPage />}
            {page === "memory" && <MemoryPage />}
            {page === "voice" && <VoicePage />}
            {page === "plugins" && <PluginsPage />}
            {page === "settings" && <SettingsPage />}
          </main>
        </div>

        {!showOnboarding && (
          <>
            <CommandPalette />
            <ApprovalDialog />
            <PushToTalkPanel />
            <ListeningPill />
          </>
        )}
        <Toast />
        {showOnboarding && <Onboarding />}
      </div>
    </TooltipProvider>
  );
}
