import { useEffect, useState } from "react";
import { Command, Copy, Minus, Moon, PanelLeft, Square, Sun, X } from "lucide-react";
import { useStore } from "@/store";
import { isTauri, nativeWindow } from "@/lib/api";
import { cn } from "@/lib/utils";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";

export function TitleBar() {
  const settings = useStore((s) => s.settings);
  const ollama = useStore((s) => s.ollama);
  const loadingOllama = useStore((s) => s.loadingOllama);
  const toggleSidebar = useStore((s) => s.toggleSidebar);
  const setPalette = useStore((s) => s.setPalette);
  const setPage = useStore((s) => s.setPage);
  const updateSettings = useStore((s) => s.updateSettings);
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    nativeWindow.isMaximized().then(setMaximized).catch(() => {});
  }, []);

  const connected = !!ollama?.connected;
  const model = settings?.ai.model?.trim();
  const theme = settings?.general.theme ?? "dark";
  const nextTheme = theme === "dark" ? "light" : "dark";

  const toggleTheme = () => {
    if (!settings) return;
    void updateSettings({ ...settings, general: { ...settings.general, theme: nextTheme } });
  };

  const onMaximize = async () => {
    try {
      setMaximized(await nativeWindow.toggleMaximize());
    } catch {
      /* ignore */
    }
  };

  return (
    <header
      data-tauri-drag-region
      className="drag-region relative z-40 flex h-10 shrink-0 items-center border-b border-sidebar-border bg-titlebar text-sidebar-foreground select-none"
    >
      <div className="flex w-[248px] shrink-0 items-center gap-1 pl-2 no-drag">
        <Tooltip>
          <TooltipTrigger asChild>
            <button
              type="button"
              onClick={toggleSidebar}
              aria-label="Toggle sidebar"
              className="flex size-8 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
            >
              <PanelLeft className="size-4" strokeWidth={1.75} />
            </button>
          </TooltipTrigger>
          <TooltipContent>Toggle sidebar · Ctrl B</TooltipContent>
        </Tooltip>
        <button
          type="button"
          onClick={() => setPage("home")}
          className="flex items-center rounded-sm px-1 py-1 outline-none focus-visible:ring-2 focus-visible:ring-ring"
          aria-label="Sollstice home"
        >
          <img src="/brand/sollstice-logo-primary.svg" alt="Sollstice" draggable={false} className="hidden h-[21px] w-auto dark:block" />
          <img src="/brand/sollstice-logo-on-light.svg" alt="Sollstice" draggable={false} className="block h-[21px] w-auto dark:hidden" />
        </button>
      </div>

      <div className="flex flex-1 items-center justify-center" data-tauri-drag-region>
        <button
          type="button"
          onClick={() => setPage("settings")}
          className="no-drag group flex items-center gap-2 rounded-full border border-border/80 bg-card/60 px-3 py-1 text-[11px] text-muted-foreground transition-colors hover:border-border hover:text-foreground"
          title="AI engine status — open Settings"
        >
          <span
            className={cn(
              "size-1.5 rounded-full",
              loadingOllama ? "animate-sollstice-pulse bg-warning" : connected ? "bg-success" : "bg-destructive",
            )}
          />
          <span className="max-w-[220px] truncate font-mono tracking-wide">
            {loadingOllama ? "Checking Ollama…" : connected ? model || "No model selected" : "Ollama offline"}
          </span>
          <span className="text-border">/</span>
          <span className="flex items-center gap-1">
            <span className="size-1.5 rounded-full bg-ember" />
            Local
          </span>
        </button>
      </div>

      <div className="flex items-center gap-0.5 pr-1 no-drag">
        <Tooltip>
          <TooltipTrigger asChild>
            <button
              type="button"
              onClick={() => setPalette(true)}
              className="mr-1 flex h-7 items-center gap-1.5 rounded-md border border-border/80 bg-card/50 px-2 text-[11px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
              aria-label="Open command palette"
            >
              <Command className="size-3" />
              <span className="font-mono">Ctrl K</span>
            </button>
          </TooltipTrigger>
          <TooltipContent>Command palette</TooltipContent>
        </Tooltip>
        <Tooltip>
          <TooltipTrigger asChild>
            <button
              type="button"
              onClick={toggleTheme}
              aria-label={`Switch to ${nextTheme} theme`}
              className="flex size-8 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
            >
              {theme === "dark" ? <Sun className="size-3.5" /> : <Moon className="size-3.5" />}
            </button>
          </TooltipTrigger>
          <TooltipContent>Switch to {nextTheme} theme</TooltipContent>
        </Tooltip>
        <div className="mx-1 h-4 w-px bg-border" />
        <button
          type="button"
          onClick={() => void nativeWindow.minimize()}
          aria-label="Minimize window"
          className="flex h-10 w-11 items-center justify-center text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
        >
          <Minus className="size-4" />
        </button>
        <button
          type="button"
          onClick={onMaximize}
          aria-label={maximized ? "Restore window" : "Maximize window"}
          className="flex h-10 w-11 items-center justify-center text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
        >
          {maximized ? <Copy className="size-3.5" /> : <Square className="size-3.5" />}
        </button>
        <button
          type="button"
          onClick={() => void nativeWindow.close()}
          aria-label="Close Sollstice"
          disabled={!isTauri()}
          className="flex h-10 w-11 items-center justify-center text-muted-foreground transition-colors hover:bg-[#c42b1c] hover:text-white"
        >
          <X className="size-4" />
        </button>
      </div>
    </header>
  );
}
