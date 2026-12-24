import { useEffect, useMemo, useRef, useState, type ComponentType } from "react";
import {
  AudioLines,
  BookMarked,
  MessageSquarePlus,
  MessageSquareText,
  MonitorUp,
  Moon,
  Puzzle,
  Search,
  Settings2,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Wand2,
} from "lucide-react";
import { useStore } from "@/store";
import type { Page } from "@/lib/types";
import { cn } from "@/lib/utils";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";

interface Command {
  id: string;
  group: string;
  label: string;
  hint?: string;
  icon: ComponentType<{ className?: string }>;
  run: () => void | Promise<void>;
}

export function CommandPalette() {
  const open = useStore((s) => s.paletteOpen);
  const setPalette = useStore((s) => s.setPalette);
  const setPage = useStore((s) => s.setPage);
  const newChat = useStore((s) => s.newChat);
  const captureScreen = useStore((s) => s.captureScreen);
  const startListening = useStore((s) => s.startListening);
  const settings = useStore((s) => s.settings);
  const updateSettings = useStore((s) => s.updateSettings);
  const conversations = useStore((s) => s.conversations);
  const openConversation = useStore((s) => s.openConversation);
  const pushToast = useStore((s) => s.pushToast);

  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      setIndex(0);
      window.setTimeout(() => inputRef.current?.focus(), 30);
    }
  }, [open]);

  const commands = useMemo<Command[]>(() => {
    const go = (page: Page) => () => {
      setPalette(false);
      setPage(page);
    };
    const theme = settings?.general.theme ?? "dark";
    const list: Command[] = [
      {
        id: "new-chat",
        group: "Actions",
        label: "New conversation",
        hint: "Ctrl N",
        icon: MessageSquarePlus,
        run: () => {
          setPalette(false);
          newChat();
        },
      },
      {
        id: "capture",
        group: "Actions",
        label: "Capture and inspect my screen",
        hint: "Computer",
        icon: MonitorUp,
        run: () => {
          setPalette(false);
          setPage("computer");
          void captureScreen();
        },
      },
      {
        id: "voice",
        group: "Actions",
        label: "Start voice capture",
        hint: "Microphone",
        icon: AudioLines,
        run: () => {
          setPalette(false);
          void startListening("button");
        },
      },
      {
        id: "theme",
        group: "Actions",
        label: theme === "dark" ? "Switch to light theme" : "Switch to dark theme",
        icon: theme === "dark" ? Sun : Moon,
        run: () => {
          if (!settings) return;
          setPalette(false);
          void updateSettings({ ...settings, general: { ...settings.general, theme: theme === "dark" ? "light" : "dark" } });
        },
      },
      {
        id: "setup",
        group: "Actions",
        label: "Run setup again",
        icon: Wand2,
        run: () => {
          if (!settings) return;
          setPalette(false);
          void updateSettings({ ...settings, general: { ...settings.general, onboarding_complete: false } });
        },
      },
      { id: "go-home", group: "Go to", label: "Home", hint: "Ctrl 1", icon: MessageSquareText, run: go("home") },
      { id: "go-computer", group: "Go to", label: "Computer", hint: "Ctrl 2", icon: MonitorUp, run: go("computer") },
      { id: "go-memory", group: "Go to", label: "Memory", hint: "Ctrl 3", icon: BookMarked, run: go("memory") },
      { id: "go-voice", group: "Go to", label: "Voice", hint: "Ctrl 4", icon: AudioLines, run: go("voice") },
      { id: "go-settings", group: "Go to", label: "Settings", hint: "Ctrl 5", icon: SlidersHorizontal, run: go("settings") },
      { id: "go-plugins", group: "Go to", label: "Plugins & MCP", hint: "Ctrl 6", icon: Puzzle, run: go("plugins") },
      {
        id: "go-ai",
        group: "Go to",
        label: "AI model settings",
        icon: Settings2,
        run: () => {
          setPalette(false);
          setPage("settings");
        },
      },
    ];
    return list;
  }, [settings, setPage, setPalette, newChat, captureScreen, startListening, updateSettings]);

  const q = query.trim().toLowerCase();
  const filteredCommands = q ? commands.filter((c) => c.label.toLowerCase().includes(q) || c.group.toLowerCase().includes(q)) : commands;
  const filteredChats = useMemo(() => {
    const chats = q
      ? conversations.filter((c) => c.title.toLowerCase().includes(q) || c.preview.toLowerCase().includes(q))
      : conversations;
    return chats.slice(0, q ? 8 : 5);
  }, [conversations, q]);

  const items = useMemo(() => {
    const cmdItems: Command[] = filteredCommands;
    const chatItems: Command[] = filteredChats.map((c) => ({
      id: `chat-${c.id}`,
      group: "Conversations",
      label: c.title,
      hint: c.preview ? c.preview.slice(0, 60) : undefined,
      icon: Sparkles,
      run: () => {
        setPalette(false);
        void openConversation(c.id);
      },
    }));
    return [...cmdItems, ...chatItems];
  }, [filteredCommands, filteredChats, openConversation, setPalette]);

  const safeIndex = items.length === 0 ? 0 : Math.min(index, items.length - 1);

  useEffect(() => {
    setIndex(0);
  }, [query, open]);

  useEffect(() => {
    const el = listRef.current?.querySelector<HTMLElement>(`[data-cmd-index="${safeIndex}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }, [safeIndex, open]);

  const runItem = (item: Command | undefined) => {
    if (!item) {
      if (q) pushToast("No commands or chats match that search.", "info");
      return;
    }
    void item.run();
  };

  const groups: { label: string; items: { item: Command; flatIndex: number }[] }[] = [];
  items.forEach((item, flatIndex) => {
    let group = groups.find((g) => g.label === item.group);
    if (!group) {
      group = { label: item.group, items: [] };
      groups.push(group);
    }
    group.items.push({ item, flatIndex });
  });

  return (
    <Dialog open={open} onOpenChange={setPalette}>
      <DialogContent
        showCloseButton={false}
        className="top-[16%] max-w-[600px] translate-y-0 gap-0 overflow-hidden border-border bg-popover p-0 shadow-2xl"
        onOpenAutoFocus={(e) => {
          e.preventDefault();
          inputRef.current?.focus();
        }}
      >
        <DialogTitle className="sr-only">Command palette</DialogTitle>
        <div className="flex items-center gap-3 border-b border-border/70 px-4">
          <Search className="size-4 shrink-0 text-muted-foreground" />
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setIndex((i) => (items.length ? (Math.min(i, items.length - 1) + 1) % items.length : 0));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setIndex((i) => (items.length ? (Math.min(i, items.length - 1) - 1 + items.length) % items.length : 0));
              } else if (e.key === "Enter") {
                e.preventDefault();
                runItem(items[safeIndex]);
              }
            }}
            placeholder="Search commands and conversations…"
            aria-label="Search commands and conversations"
            className="h-[52px] min-w-0 flex-1 bg-transparent text-[15px] text-foreground outline-none placeholder:text-muted-foreground/65"
          />
          <kbd className="hidden shrink-0 rounded border border-border px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground sm:block">
            Esc
          </kbd>
        </div>
        <div ref={listRef} className="scrollbar-thin max-h-[380px] overflow-y-auto p-2" role="listbox" aria-label="Commands">
          {items.length === 0 && (
            <div className="px-3 py-8 text-center text-sm text-muted-foreground">
              {q ? (
                <>
                  Nothing matches “{query}”.
                  <span className="mt-1 block text-xs text-muted-foreground/70">Try a page name, an action, or words from a chat title.</span>
                </>
              ) : (
                "No commands available."
              )}
            </div>
          )}
          {groups.map((group) => (
            <div key={group.label} className="mb-1.5">
              <p className="label-mono px-2.5 pb-1 pt-1.5 text-[10px]">{group.label}</p>
              {group.items.map(({ item, flatIndex }) => {
                const Icon = item.icon;
                const selected = flatIndex === safeIndex;
                return (
                  <button
                    key={item.id}
                    type="button"
                    role="option"
                    aria-selected={selected}
                    data-cmd-index={flatIndex}
                    onMouseEnter={() => setIndex(flatIndex)}
                    onClick={() => runItem(item)}
                    className={cn(
                      "flex w-full items-center gap-3 rounded-lg px-2.5 py-2 text-left text-[13px] transition-colors",
                      selected ? "bg-accent text-foreground" : "text-muted-foreground hover:text-foreground",
                    )}
                  >
                    <Icon className={cn("size-4 shrink-0", selected ? "text-ember" : "text-muted-foreground")} />
                    <span className="min-w-0 flex-1 truncate">{item.label}</span>
                    {item.hint && (
                      <span className="max-w-[190px] shrink-0 truncate font-mono text-[10px] text-muted-foreground/70">{item.hint}</span>
                    )}
                  </button>
                );
              })}
            </div>
          ))}
        </div>
        <div className="flex items-center gap-4 border-t border-border/70 bg-background/40 px-4 py-2 font-mono text-[10px] text-muted-foreground/70">
          <span>↑↓ move</span>
          <span>↵ open</span>
          <span>esc close</span>
        </div>
      </DialogContent>
    </Dialog>
  );
}
