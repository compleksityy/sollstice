import { useMemo, useState } from "react";
import {
  AudioLines,
  BookMarked,
  MessageSquareText,
  MonitorUp,
  Pencil,
  Plus,
  Puzzle,
  Search,
  Settings2,
  SlidersHorizontal,
  Trash2,
} from "lucide-react";
import { useStore } from "@/store";
import type { Conversation, Page } from "@/lib/types";
import { groupConversations } from "@/lib/format";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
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

const NAV: { id: Page; label: string; icon: typeof MessageSquareText; hint: string }[] = [
  { id: "home", label: "Home", icon: MessageSquareText, hint: "Ctrl 1" },
  { id: "computer", label: "Computer", icon: MonitorUp, hint: "Ctrl 2" },
  { id: "memory", label: "Memory", icon: BookMarked, hint: "Ctrl 3" },
  { id: "voice", label: "Voice", icon: AudioLines, hint: "Ctrl 4" },
  { id: "settings", label: "Settings", icon: SlidersHorizontal, hint: "Ctrl 5" },
  { id: "plugins", label: "Plugins", icon: Puzzle, hint: "Ctrl 6" },
];

export function Sidebar() {
  const page = useStore((s) => s.page);
  const setPage = useStore((s) => s.setPage);
  const conversations = useStore((s) => s.conversations);
  const activeId = useStore((s) => s.activeConversationId);
  const stream = useStore((s) => s.stream);
  const settings = useStore((s) => s.settings);
  const ollama = useStore((s) => s.ollama);
  const newChat = useStore((s) => s.newChat);
  const openConversation = useStore((s) => s.openConversation);
  const deleteConversation = useStore((s) => s.deleteConversation);
  const deleteAllConversations = useStore((s) => s.deleteAllConversations);
  const renameConversation = useStore((s) => s.renameConversation);

  const [filter, setFilter] = useState("");
  const [renaming, setRenaming] = useState<Conversation | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [deleting, setDeleting] = useState<Conversation | null>(null);
  const [deletingAll, setDeletingAll] = useState(false);

  const groups = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const list = q
      ? conversations.filter((c) => c.title.toLowerCase().includes(q) || c.preview.toLowerCase().includes(q))
      : conversations;
    return groupConversations(list);
  }, [conversations, filter]);

  const startRename = (c: Conversation) => {
    setRenameValue(c.title);
    setRenaming(c);
  };

  const submitRename = async () => {
    if (!renaming) return;
    const ok = await renameConversation(renaming.id, renameValue);
    if (ok) setRenaming(null);
  };

  const confirmDelete = async () => {
    if (!deleting) return;
    const id = deleting.id;
    setDeleting(null);
    await deleteConversation(id);
  };

  const confirmDeleteAll = async () => {
    setDeletingAll(false);
    await deleteAllConversations();
  };

  return (
    <aside className="flex w-[248px] shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground">
      <div className="px-3 pt-3 pb-2">
        <Button
          type="button"
          onClick={newChat}
          className="h-9 w-full justify-start gap-2 rounded-lg bg-primary px-3 text-primary-foreground shadow-none hover:bg-primary/90"
        >
          <Plus className="size-4" strokeWidth={2} />
          <span className="font-medium">New conversation</span>
          <kbd className="ml-auto rounded border border-primary-foreground/20 px-1.5 py-0.5 font-mono text-[10px] opacity-70">
            Ctrl N
          </kbd>
        </Button>
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() => setDeletingAll(true)}
          disabled={conversations.length === 0}
          className="mt-2 h-8 w-full justify-start gap-2 rounded-lg px-3 text-xs text-muted-foreground hover:text-destructive"
          title="Delete every conversation on this PC (saved memories stay)"
        >
          <Trash2 className="size-3.5" />
          <span>Delete all chats</span>
        </Button>
      </div>

      <nav className="px-3 py-1" aria-label="Main">
        <ul className="space-y-0.5">
          {NAV.map((item) => {
            const active = page === item.id;
            const Icon = item.icon;
            return (
              <li key={item.id}>
                <button
                  type="button"
                  onClick={() => setPage(item.id)}
                  aria-current={active ? "page" : undefined}
                  className={cn(
                    "group relative flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-[13px] transition-colors",
                    active
                      ? "bg-sidebar-accent font-medium text-foreground"
                      : "text-muted-foreground hover:bg-sidebar-accent/60 hover:text-foreground",
                  )}
                >
                  {active && <span className="absolute left-0 top-1/2 h-4 w-[2px] -translate-y-1/2 rounded-full bg-ember" />}
                  <Icon className={cn("size-4", active ? "text-ember" : "text-muted-foreground group-hover:text-foreground")} strokeWidth={1.75} />
                  <span>{item.label}</span>
                  <span className="ml-auto font-mono text-[10px] text-muted-foreground/0 transition-colors group-hover:text-muted-foreground/70">
                    {item.hint}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </nav>

      <div className="mx-3 my-2 h-px bg-sidebar-border" />

      <div className="flex min-h-0 flex-1 flex-col px-3">
        <div className="flex items-center justify-between px-1.5 pb-1.5">
          <span className="label-mono">Conversations</span>
          <span className="font-mono text-[10px] text-muted-foreground/70">{conversations.length}</span>
        </div>
        <div className="relative mb-2">
          <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground/70" />
          <Input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="Filter chats"
            aria-label="Filter conversations"
            className="h-8 rounded-md border-transparent bg-sidebar-accent/50 pl-8 text-[12px] shadow-none placeholder:text-muted-foreground/60 focus-visible:border-input focus-visible:bg-background"
          />
        </div>

        <div className="scrollbar-thin -mx-1 min-h-0 flex-1 overflow-y-auto px-1 pb-2">
          {groups.length === 0 && (
            <p className="px-2 py-6 text-center text-xs leading-relaxed text-muted-foreground">
              {filter.trim() ? "No chats match that filter." : "No conversations yet. Start one above — it stays on this PC."}
            </p>
          )}
          {groups.map((group) => (
            <div key={group.label} className="mb-3">
              <p className="px-2 pb-1 pt-1 font-mono text-[10px] uppercase tracking-[0.09em] text-muted-foreground/60">
                {group.label}
              </p>
              <ul className="space-y-0.5">
                {group.items.map((c) => {
                  const active = page === "home" && activeId === c.id;
                  const running = stream?.conversationId === c.id;
                  return (
                    <li key={c.id} className="group relative">
                      <button
                        type="button"
                        onClick={() => void openConversation(c.id)}
                        aria-current={active ? "true" : undefined}
                        className={cn(
                          "flex w-full items-center gap-2 rounded-md py-1.5 pl-2.5 pr-14 text-left text-[13px] transition-colors",
                          active
                            ? "bg-sidebar-accent text-foreground"
                            : "text-muted-foreground hover:bg-sidebar-accent/60 hover:text-foreground",
                        )}
                      >
                        {active && <span className="absolute left-0 top-1/2 h-3.5 w-[2px] -translate-y-1/2 rounded-full bg-ember" />}
                        <span className="truncate">{c.title}</span>
                        {running && <span className="ml-auto size-1.5 shrink-0 animate-sollstice-pulse rounded-full bg-ember" aria-label="Replying" />}
                      </button>
                      <div className="absolute right-1 top-1/2 flex -translate-y-1/2 items-center gap-0.5 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
                        <button
                          type="button"
                          onClick={() => startRename(c)}
                          aria-label={`Rename ${c.title}`}
                          className="flex size-6 items-center justify-center rounded text-muted-foreground hover:bg-background/70 hover:text-foreground"
                        >
                          <Pencil className="size-3" />
                        </button>
                        <button
                          type="button"
                          onClick={() => setDeleting(c)}
                          aria-label={`Delete ${c.title}`}
                          className="flex size-6 items-center justify-center rounded text-muted-foreground hover:bg-background/70 hover:text-destructive"
                        >
                          <Trash2 className="size-3" />
                        </button>
                      </div>
                    </li>
                  );
                })}
              </ul>
            </div>
          ))}
        </div>
      </div>

      <div className="border-t border-sidebar-border p-3">
        <button
          type="button"
          onClick={() => setPage("settings")}
          className="w-full rounded-lg border border-sidebar-border bg-card/50 p-3 text-left transition-colors hover:border-border hover:bg-card"
        >
          <div className="flex items-center gap-2">
            <span className={cn("size-1.5 rounded-full", ollama?.connected ? "bg-success" : "bg-destructive")} />
            <span className="label-mono text-[10px]">{ollama?.connected ? "Ollama connected" : "Ollama offline"}</span>
            <Settings2 className="ml-auto size-3.5 text-muted-foreground" />
          </div>
          <p className="mt-1.5 truncate text-[13px] font-medium text-foreground">
            {settings?.ai.model || "No model selected"}
          </p>
          <p className="mt-0.5 truncate font-mono text-[10px] text-muted-foreground">
            {ollama?.version ? `v${ollama.version} · ` : ""}
            {settings?.ai.ollama_url.replace(/^https?:\/\//, "")}
          </p>
        </button>
        <p className="mt-2 px-1 text-[10.5px] leading-relaxed text-muted-foreground/70">
          Local-first. No account, no telemetry.
        </p>
      </div>

      {/* Rename dialog */}
      <Dialog open={!!renaming} onOpenChange={(open) => !open && setRenaming(null)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle className="font-display">Rename conversation</DialogTitle>
            <DialogDescription>Give this chat a name you will recognise later.</DialogDescription>
          </DialogHeader>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void submitRename();
            }}
          >
            <Input
              autoFocus
              value={renameValue}
              onChange={(e) => setRenameValue(e.target.value)}
              maxLength={80}
              aria-label="Conversation title"
            />
            <DialogFooter className="mt-4">
              <Button type="button" variant="ghost" onClick={() => setRenaming(null)}>
                Cancel
              </Button>
              <Button type="submit" disabled={!renameValue.trim()}>
                Save name
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {/* Delete all confirmation */}
      <AlertDialog open={deletingAll} onOpenChange={setDeletingAll}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle className="font-display">Delete all chats?</AlertDialogTitle>
            <AlertDialogDescription>
              All {conversations.length} {conversations.length === 1 ? "conversation" : "conversations"} and their messages will be removed from this computer. This cannot be undone. Saved memories, desktop activity and settings are not affected.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep chats</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => void confirmDeleteAll()}
              className="bg-destructive text-white hover:bg-destructive/90"
            >
              Delete all chats
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      {/* Delete confirmation */}
      <AlertDialog open={!!deleting} onOpenChange={(open) => !open && setDeleting(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle className="font-display">Delete this conversation?</AlertDialogTitle>
            <AlertDialogDescription>
              “{deleting?.title}” and its messages will be removed from this computer. This cannot be undone. Saved memories are not affected.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep it</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => void confirmDelete()}
              className="bg-destructive text-white hover:bg-destructive/90"
            >
              Delete conversation
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </aside>
  );
}
