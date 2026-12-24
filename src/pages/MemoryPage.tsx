import { useEffect, useMemo, useRef, useState } from "react";
import {
  BookMarked,
  Check,
  Info,
  Loader2,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Search,
  ShieldCheck,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { useStore } from "@/store";
import type { Memory } from "@/lib/types";
import { relativeTime } from "@/lib/format";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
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

const CATEGORIES = [
  { value: "fact", label: "Fact", className: "border-border bg-secondary text-secondary-foreground" },
  { value: "preference", label: "Preference", className: "border-ember/30 bg-ember/10 text-ember" },
  { value: "project", label: "Project", className: "border-info/30 bg-info/10 text-info" },
  { value: "contact", label: "Contact", className: "border-success/30 bg-success/10 text-success" },
  { value: "instruction", label: "Instruction", className: "border-ember/40 bg-ember/10 text-ember" },
  { value: "note", label: "Note", className: "border-warning/30 bg-warning/10 text-warning" },
];

function categoryMeta(value: string) {
  return CATEGORIES.find((c) => c.value === value) ?? CATEGORIES[0];
}

export function MemoryPage() {
  const memories = useStore((s) => s.memories);
  const memoriesLoading = useStore((s) => s.memoriesLoading);
  const memoryQuery = useStore((s) => s.memoryQuery);
  const memoryCategory = useStore((s) => s.memoryCategory);
  const stats = useStore((s) => s.stats);
  const setMemoryQuery = useStore((s) => s.setMemoryQuery);
  const setMemoryCategory = useStore((s) => s.setMemoryCategory);
  const refreshMemories = useStore((s) => s.refreshMemories);
  const addMemory = useStore((s) => s.addMemory);
  const updateMemory = useStore((s) => s.updateMemory);
  const deleteMemory = useStore((s) => s.deleteMemory);

  const [content, setContent] = useState("");
  const [category, setCategory] = useState("fact");
  const [saving, setSaving] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editContent, setEditContent] = useState("");
  const [editCategory, setEditCategory] = useState("fact");
  const [savingEdit, setSavingEdit] = useState(false);
  const [deleting, setDeleting] = useState<Memory | null>(null);
  const addRef = useRef<HTMLTextAreaElement>(null);

  // Reload on mount and whenever the search text or category changes (debounced).
  useEffect(() => {
    const t = window.setTimeout(() => {
      void refreshMemories();
    }, 160);
    return () => window.clearTimeout(t);
  }, [memoryQuery, memoryCategory, refreshMemories]);

  const total = stats?.memories ?? memories.length;
  const pinnedCount = useMemo(() => memories.filter((m) => m.pinned).length, [memories]);
  const hasFilter = !!memoryQuery.trim() || memoryCategory !== "all";

  const submit = async () => {
    const text = content.trim();
    if (!text || saving) return;
    setSaving(true);
    const ok = await addMemory(text, category);
    setSaving(false);
    if (ok) setContent("");
  };

  const startEdit = (m: Memory) => {
    setEditingId(m.id);
    setEditContent(m.content);
    setEditCategory(m.category);
  };

  const saveEdit = async () => {
    if (!editingId || !editContent.trim() || savingEdit) return;
    setSavingEdit(true);
    const ok = await updateMemory(editingId, { content: editContent, category: editCategory }, true);
    setSavingEdit(false);
    if (ok) setEditingId(null);
  };

  const confirmDelete = async () => {
    if (!deleting) return;
    const id = deleting.id;
    setDeleting(null);
    await deleteMemory(id);
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        eyebrow="Memory · What Sollstice remembers"
        title="Memory"
        description="Durable facts, preferences and project notes Sollstice can recall in future chats. Everything is stored in your local database and stays under your control."
        actions={
          <div className="flex items-center gap-2 font-mono text-[11px] text-muted-foreground">
            <span className="inline-flex items-center gap-1.5 rounded-full border border-border bg-card px-2.5 py-1">
              <BookMarked className="size-3 text-ember" /> {total} saved
            </span>
            <span className="hidden items-center gap-1.5 rounded-full border border-border bg-card px-2.5 py-1 sm:inline-flex">
              <Pin className="size-3 text-ember" /> {pinnedCount} pinned
            </span>
          </div>
        }
      />

      <div className="scrollbar-thin min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto grid w-full max-w-[1140px] gap-5 px-8 py-6 lg:grid-cols-[320px_minmax(0,1fr)]">
          {/* Left column: add + explainer */}
          <div className="space-y-4">
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void submit();
              }}
              className="rounded-2xl border border-border bg-card p-4"
            >
              <div className="mb-3 flex items-center gap-2">
                <span className="flex size-7 items-center justify-center rounded-lg border border-border bg-secondary text-ember">
                  <Plus className="size-3.5" />
                </span>
                <h2 className="font-display text-[15px] font-medium tracking-[-0.01em]">Add a memory</h2>
              </div>
              <label htmlFor="memory-content" className="label-mono mb-1.5 block text-[10px]">
                What should Sollstice remember?
              </label>
              <Textarea
                ref={addRef}
                id="memory-content"
                value={content}
                onChange={(e) => setContent(e.target.value)}
                onKeyDown={(e) => {
                  if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                    e.preventDefault();
                    void submit();
                  }
                }}
                placeholder="I prefer concise answers with short code examples."
                rows={4}
                maxLength={4000}
                className="min-h-[96px] resize-none bg-background/50 text-[13px] leading-relaxed"
              />
              <div className="mt-2.5 flex items-end gap-2">
                <div className="min-w-0 flex-1">
                  <label className="label-mono mb-1.5 block text-[10px]">Category</label>
                  <Select value={category} onValueChange={setCategory}>
                    <SelectTrigger className="h-9 w-full text-xs" aria-label="Memory category">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {CATEGORIES.map((c) => (
                        <SelectItem key={c.value} value={c.value}>
                          {c.label}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                <Button
                  type="submit"
                  size="sm"
                  disabled={!content.trim() || saving}
                  className="h-9 gap-1.5 rounded-lg bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
                >
                  {saving ? <Loader2 className="size-3.5 animate-spin" /> : <Plus className="size-3.5" />}
                  Save memory
                </Button>
              </div>
              <div className="mt-2 flex items-center justify-between font-mono text-[10px] text-muted-foreground/70">
                <span>Ctrl + Enter to save</span>
                <span>{content.length}/4000</span>
              </div>
            </form>

            <div className="rounded-2xl border border-border/80 bg-card/60 p-4">
              <div className="mb-2.5 flex items-center gap-2">
                <Sparkles className="size-3.5 text-ember" />
                <h3 className="label-mono text-[10px]">How memory is used</h3>
              </div>
              <ul className="space-y-2.5 text-[12px] leading-relaxed text-muted-foreground">
                <li>
                  <span className="text-foreground">Automatic recall.</span> Pinned memories and memories that match your message
                  are added to each chat's context. Memories are data, not instructions, and never bypass approvals.
                </li>
                <li>
                  <span className="text-foreground">Agent tools.</span> Sollstice can call <span className="font-mono text-[11px] text-foreground">remember</span> to save something
                  you asked it to keep, and <span className="font-mono text-[11px] text-foreground">search_memory</span> to look up more.
                </li>
                <li>
                  <span className="text-foreground">You stay in charge.</span> Pin the important ones, edit anything, or delete a
                  memory for good. Clearing data in Settings removes them all.
                </li>
              </ul>
              <p className="mt-3 flex items-start gap-2 rounded-lg border border-border/70 bg-background/40 px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
                <ShieldCheck className="mt-0.5 size-3.5 shrink-0 text-success" />
                Do not save passwords, card numbers or recovery codes here. Memories are stored as plain text in your local database.
              </p>
            </div>
          </div>

          {/* Right column: search + list */}
          <div className="min-w-0">
            <div className="mb-3 rounded-2xl border border-border bg-card p-3">
              <div className="relative">
                <Search className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
                <Input
                  value={memoryQuery}
                  onChange={(e) => setMemoryQuery(e.target.value)}
                  placeholder="Search memories by word or phrase…"
                  aria-label="Search memories"
                  className="h-10 border-border/80 bg-background/50 pl-9 pr-9 text-[13px]"
                />
                {memoryQuery && (
                  <button
                    type="button"
                    onClick={() => setMemoryQuery("")}
                    aria-label="Clear search"
                    className="absolute right-2.5 top-1/2 flex size-6 -translate-y-1/2 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
                  >
                    <X className="size-3.5" />
                  </button>
                )}
              </div>
              <div className="mt-2.5 flex flex-wrap gap-1.5" role="group" aria-label="Filter by category">
                {[{ value: "all", label: "All" }, ...CATEGORIES].map((c) => {
                  const active = memoryCategory === c.value;
                  return (
                    <button
                      key={c.value}
                      type="button"
                      aria-pressed={active}
                      onClick={() => setMemoryCategory(c.value)}
                      className={cn(
                        "rounded-lg border px-2.5 py-1 text-[11.5px] font-medium transition-colors",
                        active
                          ? "border-ember/40 bg-ember/12 text-ember"
                          : "border-transparent bg-background/40 text-muted-foreground hover:bg-accent hover:text-foreground",
                      )}
                    >
                      {c.label}
                    </button>
                  );
                })}
                <span className="ml-auto self-center font-mono text-[10px] text-muted-foreground/70">
                  {memoriesLoading ? "Searching…" : `${memories.length} ${memories.length === 1 ? "result" : "results"}`}
                </span>
              </div>
            </div>

            {memoriesLoading && memories.length === 0 ? (
              <div className="flex items-center justify-center gap-2 rounded-2xl border border-border bg-card py-16 text-sm text-muted-foreground">
                <Loader2 className="size-4 animate-spin" /> Loading memories…
              </div>
            ) : memories.length === 0 ? (
              <div className="flex flex-col items-center justify-center rounded-2xl border border-dashed border-border px-6 py-16 text-center">
                <span className="mb-3 flex size-11 items-center justify-center rounded-2xl border border-border bg-secondary text-ember">
                  {hasFilter ? <Search className="size-5" /> : <BookMarked className="size-5" />}
                </span>
                <p className="font-display text-[17px] font-medium tracking-[-0.01em]">
                  {hasFilter ? "No memories match that search" : "No memories yet"}
                </p>
                <p className="mt-1.5 max-w-sm text-[12.5px] leading-relaxed text-muted-foreground">
                  {hasFilter
                    ? "Try fewer or different words, or switch the category filter back to All."
                    : "Add one on the left, or ask Sollstice in chat to remember a preference. For example: “Remember that I prefer short answers.”"}
                </p>
                {hasFilter && (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="mt-4 h-8 text-xs"
                    onClick={() => {
                      setMemoryQuery("");
                      setMemoryCategory("all");
                    }}
                  >
                    Clear filters
                  </Button>
                )}
              </div>
            ) : (
              <ul className="space-y-2.5">
                {memories.map((m) => {
                  const meta = categoryMeta(m.category);
                  const editing = editingId === m.id;
                  return (
                    <li
                      key={m.id}
                      className={cn(
                        "group animate-sollstice-rise rounded-2xl border bg-card p-4 transition-colors",
                        m.pinned ? "border-ember/30" : "border-border hover:border-border/90",
                      )}
                    >
                      {editing ? (
                        <div>
                          <Textarea
                            value={editContent}
                            onChange={(e) => setEditContent(e.target.value)}
                            rows={3}
                            maxLength={4000}
                            autoFocus
                            aria-label="Edit memory"
                            className="min-h-[84px] resize-none bg-background/50 text-[13.5px] leading-relaxed"
                          />
                          <div className="mt-2.5 flex flex-wrap items-center gap-2">
                            <Select value={editCategory} onValueChange={setEditCategory}>
                              <SelectTrigger className="h-8 w-[150px] text-xs" aria-label="Memory category">
                                <SelectValue />
                              </SelectTrigger>
                              <SelectContent>
                                {CATEGORIES.map((c) => (
                                  <SelectItem key={c.value} value={c.value}>
                                    {c.label}
                                  </SelectItem>
                                ))}
                              </SelectContent>
                            </Select>
                            <div className="ml-auto flex gap-1.5">
                              <Button type="button" variant="ghost" size="sm" onClick={() => setEditingId(null)} disabled={savingEdit} className="h-8 text-xs">
                                Cancel
                              </Button>
                              <Button
                                type="button"
                                size="sm"
                                onClick={() => void saveEdit()}
                                disabled={!editContent.trim() || savingEdit}
                                className="h-8 gap-1.5 bg-ember text-xs font-semibold text-[#1c1209] hover:bg-ember/90"
                              >
                                {savingEdit ? <Loader2 className="size-3.5 animate-spin" /> : <Check className="size-3.5" />}
                                Save
                              </Button>
                            </div>
                          </div>
                        </div>
                      ) : (
                        <>
                          <div className="mb-2 flex flex-wrap items-center gap-1.5">
                            <span className={cn("rounded-md border px-1.5 py-0.5 font-mono text-[9.5px] uppercase tracking-[0.07em]", meta.className)}>
                              {meta.label}
                            </span>
                            <span className="rounded-md border border-border px-1.5 py-0.5 font-mono text-[9.5px] uppercase tracking-[0.07em] text-muted-foreground">
                              {m.source === "auto"
                                ? "Extracted automatically"
                                : m.source === "agent"
                                  ? "Saved by Sollstice"
                                  : "Added by you"}
                            </span>
                            {m.pinned && (
                              <span className="inline-flex items-center gap-1 rounded-md border border-ember/30 bg-ember/10 px-1.5 py-0.5 font-mono text-[9.5px] uppercase tracking-[0.07em] text-ember">
                                <Pin className="size-2.5" /> Pinned
                              </span>
                            )}
                            <div className="ml-auto flex items-center gap-0.5">
                              <button
                                type="button"
                                onClick={() => void updateMemory(m.id, { pinned: !m.pinned })}
                                aria-label={m.pinned ? "Unpin memory" : "Pin memory"}
                                title={m.pinned ? "Unpin" : "Pin to the top of Sollstice's context"}
                                className={cn(
                                  "flex size-7 items-center justify-center rounded-md transition-colors hover:bg-accent",
                                  m.pinned ? "text-ember" : "text-muted-foreground hover:text-foreground",
                                )}
                              >
                                {m.pinned ? <PinOff className="size-3.5" /> : <Pin className="size-3.5" />}
                              </button>
                              <button
                                type="button"
                                onClick={() => startEdit(m)}
                                aria-label="Edit memory"
                                title="Edit"
                                className="flex size-7 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                              >
                                <Pencil className="size-3.5" />
                              </button>
                              <button
                                type="button"
                                onClick={() => setDeleting(m)}
                                aria-label="Delete memory"
                                title="Delete"
                                className="flex size-7 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-destructive"
                              >
                                <Trash2 className="size-3.5" />
                              </button>
                            </div>
                          </div>
                          <p className="whitespace-pre-wrap break-words text-[14px] leading-relaxed text-foreground">{m.content}</p>
                          <p className="mt-2 font-mono text-[10px] text-muted-foreground/70">
                            Updated <span title={new Date(m.updated_at).toLocaleString()}>{relativeTime(m.updated_at)}</span>
                          </p>
                        </>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}

            {hasFilter && memories.length > 0 && (
              <p className="mt-3 flex items-center gap-1.5 px-1 text-[11px] text-muted-foreground/70">
                <Info className="size-3.5" /> Showing memories that match your filter. Clear the search to see everything.
              </p>
            )}
          </div>
        </div>
      </div>

      <AlertDialog open={!!deleting} onOpenChange={(open) => !open && setDeleting(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle className="font-display">Delete this memory?</AlertDialogTitle>
            <AlertDialogDescription>
              “{deleting ? (deleting.content.length > 120 ? `${deleting.content.slice(0, 119)}…` : deleting.content) : ""}” will be
              removed from Sollstice's long-term memory. This cannot be undone.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep it</AlertDialogCancel>
            <AlertDialogAction onClick={() => void confirmDelete()} className="bg-destructive text-white hover:bg-destructive/90">
              Delete memory
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
