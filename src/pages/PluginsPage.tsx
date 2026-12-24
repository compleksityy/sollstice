import { useEffect, useState, type ReactNode } from "react";
import {
  CircleAlert,
  FolderOpen,
  KeyRound,
  Loader2,
  PackagePlus,
  Pencil,
  Plus,
  Puzzle,
  RefreshCw,
  Server,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import { useStore } from "@/store";
import { cn } from "@/lib/utils";
import type {
  ExtensionStatus,
  McpServerInfo,
  McpServerInput,
  PluginInfo,
  SettingFieldInfo,
} from "@/lib/types";
import { PageHeader, SectionLabel } from "@/components/layout/PageHeader";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Switch } from "@/components/ui/switch";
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

const STATUS_LABEL: Record<ExtensionStatus, string> = {
  connected: "Connected",
  disabled: "Disabled",
  needs_approval: "Needs permission approval",
  error: "Error",
};

function StatusPill({ status }: { status: ExtensionStatus }) {
  const tone =
    status === "connected"
      ? "border-success/30 bg-success/10 text-success"
      : status === "error"
        ? "border-destructive/30 bg-destructive/10 text-destructive"
        : status === "needs_approval"
          ? "border-ember/30 bg-ember/10 text-ember"
          : "border-border bg-background/60 text-muted-foreground";
  const dot =
    status === "connected"
      ? "bg-success"
      : status === "error"
        ? "bg-destructive"
        : status === "needs_approval"
          ? "bg-ember"
          : "bg-muted-foreground/60";
  return (
    <span className={cn("inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 font-mono text-[10px] tracking-[0.02em]", tone)}>
      <span className={cn("size-1.5 rounded-full", dot)} />
      {STATUS_LABEL[status] ?? status}
    </span>
  );
}

function ApprovalTag({ approval }: { approval: string }) {
  if (approval === "none") {
    return (
      <span className="rounded-full border border-border px-1.5 py-0 font-mono text-[9.5px] uppercase tracking-[0.05em] text-muted-foreground">
        No approval needed
      </span>
    );
  }
  return (
    <span className="rounded-full border border-ember/30 bg-ember/10 px-1.5 py-0 font-mono text-[9.5px] uppercase tracking-[0.05em] text-ember">
      Asks each time
    </span>
  );
}

function SmallTag({ children, tone }: { children: ReactNode; tone: "danger" | "ok" | "muted" }) {
  return (
    <span
      className={cn(
        "rounded-full border px-1.5 py-0 font-mono text-[9.5px] uppercase tracking-[0.05em]",
        tone === "danger"
          ? "border-destructive/30 bg-destructive/10 text-destructive"
          : tone === "ok"
            ? "border-success/30 bg-success/10 text-success"
            : "border-border text-muted-foreground",
      )}
    >
      {children}
    </span>
  );
}

function ErrorBox({ text }: { text: string }) {
  return (
    <div className="mt-3 flex items-start gap-2 rounded-xl border border-destructive/30 bg-destructive/10 px-3 py-2.5 text-[12px] leading-relaxed text-destructive">
      <CircleAlert className="mt-0.5 size-3.5 shrink-0" />
      <span className="min-w-0 break-words">{text}</span>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Plugin cards
// ---------------------------------------------------------------------------

function PluginSettingField({ pluginId, field, value }: { pluginId: string; field: SettingFieldInfo; value: unknown }) {
  const setPluginSetting = useStore((s) => s.setPluginSetting);
  const pushToast = useStore((s) => s.pushToast);
  const [text, setText] = useState(value === null || value === undefined ? "" : String(value));
  const [saving, setSaving] = useState(false);
  const inputId = `plugin-setting-${pluginId}-${field.key}`;

  useEffect(() => {
    setText(value === null || value === undefined ? "" : String(value));
  }, [value]);

  const save = async (next: unknown) => {
    setSaving(true);
    await setPluginSetting(pluginId, field.key, next);
    setSaving(false);
  };

  const commitText = async () => {
    if (field.type === "number") {
      const n = Number(text.trim());
      if (text.trim() === "" || !Number.isFinite(n)) {
        pushToast(`“${field.label}” must be a number.`, "error");
        setText(String(value ?? field.default ?? 0));
        return;
      }
      if (n === Number(value)) return;
      await save(n);
    } else {
      if (text === String(value ?? "")) return;
      await save(text);
    }
  };

  return (
    <div className="rounded-xl border border-border/70 bg-background/40 px-3 py-2.5">
      <div className="flex items-center justify-between gap-2">
        <label htmlFor={inputId} className="text-[12px] font-medium text-foreground">
          {field.label}
        </label>
        {field.type === "boolean" && (
          <Switch
            size="sm"
            checked={Boolean(value)}
            onCheckedChange={(checked) => void save(checked)}
            aria-label={field.label}
          />
        )}
        {saving && field.type === "boolean" && <Loader2 className="size-3 animate-spin text-muted-foreground" />}
      </div>
      {field.type === "select" && (
        <select
          id={inputId}
          value={String(value ?? "")}
          disabled={saving}
          onChange={(e) => void save(e.target.value)}
          className="mt-1.5 h-8 w-full rounded-md border border-input bg-background px-2 text-[12.5px] text-foreground outline-none focus-visible:border-ring disabled:opacity-50"
        >
          {field.options.map((option) => (
            <option key={option} value={option}>
              {option}
            </option>
          ))}
        </select>
      )}
      {field.type !== "select" && field.type !== "boolean" && (
        <div className="mt-1.5 flex items-center gap-2">
          <Input
            id={inputId}
            type={field.type === "number" ? "number" : "text"}
            value={text}
            disabled={saving}
            onChange={(e) => setText(e.target.value)}
            onBlur={() => void commitText()}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void commitText();
              }
            }}
            className="h-8 text-[12.5px]"
          />
          {saving && <Loader2 className="size-3.5 shrink-0 animate-spin text-muted-foreground" />}
        </div>
      )}
      {field.description && <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">{field.description}</p>}
    </div>
  );
}

function PluginCard({ plugin, onRemove }: { plugin: PluginInfo; onRemove: () => void }) {
  const setPluginEnabled = useStore((s) => s.setPluginEnabled);
  const setPluginPermission = useStore((s) => s.setPluginPermission);
  const setPluginToolEnabled = useStore((s) => s.setPluginToolEnabled);
  const runPluginCommand = useStore((s) => s.runPluginCommand);
  const [commandOutput, setCommandOutput] = useState<{ title: string; ok: boolean; output: string } | null>(null);
  const [runningCommand, setRunningCommand] = useState<string | null>(null);

  const runCommand = async (commandId: string, title: string) => {
    setRunningCommand(commandId);
    const result = await runPluginCommand(plugin.id, commandId);
    setRunningCommand(null);
    if (result) setCommandOutput({ title, ok: result.ok, output: result.output });
  };

  return (
    <section className="rounded-2xl border border-border bg-card p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-3">
          <span className="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-xl border border-border bg-secondary text-ember">
            <Puzzle className="size-[18px]" strokeWidth={1.8} />
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="font-display text-[16px] font-medium tracking-[-0.01em] text-foreground">{plugin.name}</h3>
              {plugin.version && <span className="font-mono text-[10.5px] text-muted-foreground">v{plugin.version}</span>}
              <StatusPill status={plugin.status} />
            </div>
            <p className="mt-0.5 font-mono text-[10.5px] text-muted-foreground/80">
              {plugin.id}
              {plugin.author ? ` · by ${plugin.author}` : ""}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <span className="text-[11px] text-muted-foreground">{plugin.enabled ? "Enabled" : "Disabled"}</span>
          <Switch
            checked={plugin.enabled}
            onCheckedChange={(value) => void setPluginEnabled(plugin.id, value)}
            aria-label={`Enable ${plugin.name}`}
          />
        </div>
      </div>

      <p className="mt-3 text-[12.5px] leading-relaxed text-muted-foreground">{plugin.description}</p>
      {plugin.error && <ErrorBox text={plugin.error} />}

      <div className="mt-4">
        <p className="label-mono mb-2">Requested permissions</p>
        {plugin.permissions.length === 0 ? (
          <p className="text-[12px] text-muted-foreground">This plugin requests no permissions.</p>
        ) : (
          <ul className="space-y-2">
            {plugin.permissions.map((permission) => (
              <li
                key={permission.id}
                className="flex items-start justify-between gap-3 rounded-xl border border-border/70 bg-background/40 px-3 py-2.5"
              >
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="text-[12.5px] font-medium text-foreground">{permission.title}</span>
                    <SmallTag tone={permission.sensitive ? "danger" : "ok"}>{permission.sensitive ? "Sensitive" : "Read-only"}</SmallTag>
                    <span className="font-mono text-[10px] text-muted-foreground/70">{permission.id}</span>
                  </div>
                  <p className="mt-1 text-[12px] leading-relaxed text-muted-foreground">{permission.description}</p>
                </div>
                <div className="flex shrink-0 flex-col items-end gap-1">
                  <Switch
                    size="sm"
                    checked={permission.approved}
                    onCheckedChange={(value) => void setPluginPermission(plugin, permission.id, value)}
                    aria-label={`Approve ${permission.title} for ${plugin.name}`}
                  />
                  <span className="font-mono text-[9.5px] uppercase tracking-[0.05em] text-muted-foreground/80">
                    {permission.approved ? "Approved" : "Not approved"}
                  </span>
                </div>
              </li>
            ))}
          </ul>
        )}
        {plugin.enabled && !plugin.approved && plugin.permissions.length > 0 && (
          <p className="mt-2 flex items-start gap-1.5 text-[11.5px] leading-relaxed text-ember">
            <ShieldAlert className="mt-0.5 size-3.5 shrink-0" />
            The plugin stays stopped until every requested permission is approved. Turning one off stops it again.
          </p>
        )}
      </div>

      {plugin.connected && plugin.tools.length > 0 && (
        <div className="mt-4">
          <p className="label-mono mb-2">AI tools</p>
          <ul className="space-y-1.5">
            {plugin.tools.map((tool) => (
              <li
                key={tool.name}
                className="flex items-start justify-between gap-3 rounded-xl border border-border/70 bg-background/40 px-3 py-2"
              >
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="font-mono text-[11.5px] text-foreground">{tool.full_name}</span>
                    <ApprovalTag approval={tool.approval} />
                  </div>
                  <p className="mt-0.5 text-[12px] leading-relaxed text-muted-foreground">{tool.description}</p>
                </div>
                <Switch
                  size="sm"
                  className="mt-1"
                  checked={!tool.disabled_by_user}
                  onCheckedChange={(value) => void setPluginToolEnabled(plugin.id, tool.name, value)}
                  aria-label={`Enable tool ${tool.name}`}
                />
              </li>
            ))}
          </ul>
        </div>
      )}
      {!plugin.connected && plugin.enabled && plugin.approved && (
        <p className="mt-4 text-[12px] text-muted-foreground">
          Tools appear here after the plugin starts. Press Refresh if it has just been enabled.
        </p>
      )}

      {plugin.connected && plugin.commands.length > 0 && (
        <div className="mt-4">
          <p className="label-mono mb-2">Commands</p>
          <div className="flex flex-wrap gap-2">
            {plugin.commands.map((command) => (
              <Button
                key={command.id}
                type="button"
                size="sm"
                variant="outline"
                disabled={runningCommand !== null}
                onClick={() => void runCommand(command.id, command.title)}
                title={command.description || command.title}
              >
                {runningCommand === command.id ? <Loader2 className="size-3.5 animate-spin" /> : <Terminal className="size-3.5" />}
                {command.title}
              </Button>
            ))}
          </div>
          {commandOutput && (
            <div className="mt-2 rounded-xl border border-border bg-background/60 p-3">
              <div className="mb-1 flex items-center justify-between gap-2">
                <span className="font-mono text-[10px] text-muted-foreground">
                  {commandOutput.title} · {commandOutput.ok ? "ok" : "failed"}
                </span>
                <button
                  type="button"
                  className="text-muted-foreground hover:text-foreground"
                  onClick={() => setCommandOutput(null)}
                  aria-label="Close command output"
                >
                  <X className="size-3.5" />
                </button>
              </div>
              <pre className="scrollbar-thin max-h-[180px] overflow-auto whitespace-pre-wrap font-mono text-[11.5px] leading-relaxed text-foreground/90">
                {commandOutput.output}
              </pre>
            </div>
          )}
        </div>
      )}

      {plugin.connected && plugin.settings_schema.length > 0 && (
        <div className="mt-4">
          <p className="label-mono mb-2">Settings</p>
          <div className="grid gap-3 sm:grid-cols-2">
            {plugin.settings_schema.map((field) => (
              <PluginSettingField
                key={`${plugin.id}-${field.key}`}
                pluginId={plugin.id}
                field={field}
                value={plugin.settings_values[field.key]}
              />
            ))}
          </div>
          <p className="mt-2 text-[11px] leading-relaxed text-muted-foreground/80">
            Plugin settings are stored in settings.json as plain text. Do not enter passwords or tokens here.
          </p>
        </div>
      )}

      <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-3">
        <p className="min-w-0 flex-1 truncate font-mono text-[10.5px] text-muted-foreground/70" title={plugin.path}>
          {plugin.path}
        </p>
        <Button
          type="button"
          size="sm"
          variant="ghost"
          className="gap-1.5 text-muted-foreground hover:text-destructive"
          onClick={onRemove}
        >
          <Trash2 className="size-3.5" /> Remove
        </Button>
      </div>
    </section>
  );
}

// ---------------------------------------------------------------------------
// MCP server cards
// ---------------------------------------------------------------------------

function McpServerCard({
  server,
  onEdit,
  onRemove,
}: {
  server: McpServerInfo;
  onEdit: () => void;
  onRemove: () => void;
}) {
  const setMcpEnabled = useStore((s) => s.setMcpEnabled);
  const setMcpToolEnabled = useStore((s) => s.setMcpToolEnabled);
  const setMcpAuth = useStore((s) => s.setMcpAuth);
  const clearMcpAuth = useStore((s) => s.clearMcpAuth);
  const updateMcpServer = useStore((s) => s.updateMcpServer);
  const pushToast = useStore((s) => s.pushToast);
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);

  const saveToken = async () => {
    if (!token.trim()) {
      pushToast("Paste the token first.", "error");
      return;
    }
    setBusy(true);
    const ok = await setMcpAuth(server.id, token);
    setBusy(false);
    if (ok) {
      setToken("");
      pushToast("Token saved in Windows Credential Manager.", "success");
    }
  };

  const removeToken = async () => {
    setBusy(true);
    await clearMcpAuth(server.id);
    setBusy(false);
    pushToast("Token removed.", "success");
  };

  const toggleTrust = async (checked: boolean) => {
    await updateMcpServer(server.id, {
      name: server.name,
      transport: server.transport === "http" ? "http" : "stdio",
      command: server.command,
      args: server.args,
      url: server.url,
      auth_header: server.auth_header || "Authorization",
      trust_read_only: checked,
    });
  };

  const launchLine = server.transport === "http" ? server.url : [server.command, ...server.args].join(" ");

  return (
    <section className="rounded-2xl border border-border bg-card p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-3">
          <span className="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-xl border border-border bg-secondary text-ember">
            <Server className="size-[18px]" strokeWidth={1.8} />
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="font-display text-[16px] font-medium tracking-[-0.01em] text-foreground">{server.name}</h3>
              <SmallTag tone="muted">{server.transport === "http" ? "Remote · HTTP" : "Local · stdio"}</SmallTag>
              <StatusPill status={server.status} />
            </div>
            <p className="mt-0.5 font-mono text-[10.5px] text-muted-foreground/80">
              {server.id}
              {server.server_name ? ` · ${server.server_name}` : ""}
              {server.protocol_version ? ` · MCP ${server.protocol_version}` : ""}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-1.5">
          <Button type="button" size="sm" variant="ghost" className="gap-1.5 text-muted-foreground hover:text-foreground" onClick={onEdit}>
            <Pencil className="size-3.5" /> Edit
          </Button>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            className="gap-1.5 text-muted-foreground hover:text-destructive"
            onClick={onRemove}
          >
            <Trash2 className="size-3.5" /> Remove
          </Button>
          <Switch
            checked={server.enabled}
            onCheckedChange={(value) => void setMcpEnabled(server.id, value)}
            aria-label={`Enable ${server.name}`}
          />
        </div>
      </div>

      {server.error && <ErrorBox text={server.error} />}

      <p className="mt-3 break-all rounded-lg border border-border/60 bg-background/40 px-2.5 py-1.5 font-mono text-[11px] text-muted-foreground">
        {launchLine || "(no command)"}
      </p>

      {server.connected && server.tools.length > 0 && (
        <div className="mt-4">
          <p className="label-mono mb-2">Tools</p>
          <ul className="space-y-1.5">
            {server.tools.map((tool) => (
              <li
                key={tool.name}
                className="flex items-start justify-between gap-3 rounded-xl border border-border/70 bg-background/40 px-3 py-2"
              >
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="font-mono text-[11.5px] text-foreground">{tool.full_name}</span>
                    {tool.read_only && <SmallTag tone="ok">Read-only</SmallTag>}
                    <ApprovalTag approval={tool.approval} />
                  </div>
                  <p className="mt-0.5 text-[12px] leading-relaxed text-muted-foreground">{tool.description}</p>
                </div>
                <Switch
                  size="sm"
                  className="mt-1"
                  checked={!tool.disabled_by_user}
                  onCheckedChange={(value) => void setMcpToolEnabled(server.id, tool.name, value)}
                  aria-label={`Enable tool ${tool.name}`}
                />
              </li>
            ))}
          </ul>
        </div>
      )}
      {server.connected && server.tools.length === 0 && (
        <p className="mt-4 text-[12px] text-muted-foreground">This server is connected but reports no tools.</p>
      )}

      <div className="mt-4 flex items-start justify-between gap-4 rounded-xl border border-border/70 bg-background/40 px-3 py-2.5">
        <div className="min-w-0">
          <p className="text-[12px] font-medium text-foreground">Trust read-only tools</p>
          <p className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
            Skip the approval dialog only for tools this server marks as read-only (readOnlyHint). Every other tool still
            asks each time, and changing this reconnects the server. Turn it on only for a server you trust.
          </p>
        </div>
        <Switch
          size="sm"
          className="mt-0.5"
          checked={server.trust_read_only}
          onCheckedChange={(value) => void toggleTrust(value)}
          aria-label={`Trust read-only tools from ${server.name}`}
        />
      </div>

      {server.transport === "http" && (
        <div className="mt-3 rounded-xl border border-border/70 bg-background/40 px-3 py-2.5">
          <div className="flex flex-wrap items-center gap-2">
            <KeyRound className="size-3.5 text-muted-foreground" />
            <p className="text-[12px] font-medium text-foreground">Access token</p>
            <span className="text-[11.5px] text-muted-foreground">
              {server.has_token
                ? `Saved in Windows Credential Manager (${server.token_hint ?? "••••"})`
                : "No token saved"}
            </span>
            {server.has_token && (
              <Button
                type="button"
                size="sm"
                variant="ghost"
                disabled={busy}
                className="ml-auto text-muted-foreground hover:text-destructive"
                onClick={() => void removeToken()}
              >
                Remove token
              </Button>
            )}
          </div>
          <div className="mt-2 flex items-center gap-2">
            <Input
              type="password"
              autoComplete="off"
              value={token}
              onChange={(e) => setToken(e.target.value)}
              placeholder={server.has_token ? "Replace token…" : "Paste token or API key"}
              className="h-8 text-[12.5px]"
              aria-label={`Token for ${server.name}`}
            />
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={busy || !token.trim()}
              onClick={() => void saveToken()}
            >
              {busy && <Loader2 className="size-3.5 animate-spin" />} Save token
            </Button>
          </div>
          <p className="mt-1.5 text-[11px] leading-relaxed text-muted-foreground">
            The token never returns to this screen. Sollstice sends it only to this server in the{" "}
            <span className="font-mono">{server.auth_header}</span> header, adding “Bearer ” for Authorization unless your
            token already starts with it.
          </p>
        </div>
      )}
    </section>
  );
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

function InstallPluginDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const installPlugin = useStore((s) => s.installPlugin);
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = async () => {
    if (!path.trim() || busy) return;
    setBusy(true);
    const ok = await installPlugin(path.trim());
    setBusy(false);
    if (ok) {
      setPath("");
      onOpenChange(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !busy && onOpenChange(next)}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle className="font-display">Install a plugin from a folder</DialogTitle>
          <DialogDescription>
            Enter the full path of a folder that contains a plugin.json manifest. Sollstice copies the folder (up to 300 files,
            20 MB) into its plugins folder. New plugins start disabled, with no permissions approved.
          </DialogDescription>
        </DialogHeader>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          <label htmlFor="plugin-install-path" className="label-mono mb-1.5 block">
            Folder path
          </label>
          <Input
            id="plugin-install-path"
            autoFocus
            value={path}
            onChange={(e) => setPath(e.target.value)}
            placeholder="C:\\Users\\you\\Downloads\\my-plugin"
            aria-label="Plugin folder path"
          />
          <p className="mt-2 text-[11.5px] leading-relaxed text-muted-foreground">
            The folder must contain plugin.json. Symbolic links are refused. The plugin's entry command runs only after you
            enable it and approve its permissions.
          </p>
          <DialogFooter className="mt-4">
            <Button type="button" variant="ghost" onClick={() => onOpenChange(false)} disabled={busy}>
              Cancel
            </Button>
            <Button type="submit" disabled={busy || !path.trim()}>
              {busy && <Loader2 className="size-4 animate-spin" />} Install plugin
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

const EMPTY_MCP_FORM: McpServerInput = {
  name: "",
  transport: "stdio",
  command: "",
  args: [],
  url: "",
  auth_header: "Authorization",
  trust_read_only: false,
};

function McpFormDialog({
  open,
  onOpenChange,
  editing,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  editing: McpServerInfo | null;
}) {
  const addMcpServer = useStore((s) => s.addMcpServer);
  const updateMcpServer = useStore((s) => s.updateMcpServer);
  const [form, setForm] = useState<McpServerInput>(EMPTY_MCP_FORM);
  const [argsText, setArgsText] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    if (editing) {
      setForm({
        name: editing.name,
        transport: editing.transport === "http" ? "http" : "stdio",
        command: editing.command,
        args: editing.args,
        url: editing.url,
        auth_header: editing.auth_header || "Authorization",
        trust_read_only: editing.trust_read_only,
      });
      setArgsText(editing.args.join("\n"));
    } else {
      setForm(EMPTY_MCP_FORM);
      setArgsText("");
    }
  }, [open, editing]);

  const patch = (next: Partial<McpServerInput>) => setForm((current) => ({ ...current, ...next }));

  const submit = async () => {
    if (saving) return;
    const payload: McpServerInput = {
      ...form,
      args: argsText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean),
    };
    setSaving(true);
    const ok = editing ? await updateMcpServer(editing.id, payload) : await addMcpServer(payload);
    setSaving(false);
    if (ok) onOpenChange(false);
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !saving && onOpenChange(next)}>
      <DialogContent className="max-h-[88vh] max-w-lg overflow-y-auto">
        <DialogHeader>
          <DialogTitle className="font-display">{editing ? "Edit MCP server" : "Add an MCP server"}</DialogTitle>
          <DialogDescription>
            {editing
              ? "Saving changes reconnects the server. Its saved token and tool switches are kept."
              : "Local servers run a command on this PC and talk MCP over stdio. Remote servers use Streamable HTTP. Every tool asks for approval unless you trust read-only tools."}
          </DialogDescription>
        </DialogHeader>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
          className="space-y-3.5"
        >
          <div>
            <label htmlFor="mcp-name" className="label-mono mb-1.5 block">
              Name
            </label>
            <Input
              id="mcp-name"
              autoFocus
              value={form.name}
              onChange={(e) => patch({ name: e.target.value })}
              maxLength={60}
              placeholder="My tools"
            />
          </div>
          <div>
            <label htmlFor="mcp-transport" className="label-mono mb-1.5 block">
              Transport
            </label>
            <select
              id="mcp-transport"
              value={form.transport}
              onChange={(e) => patch({ transport: e.target.value === "http" ? "http" : "stdio" })}
              className="h-9 w-full rounded-md border border-input bg-background px-2.5 text-sm text-foreground outline-none focus-visible:border-ring"
            >
              <option value="stdio">Local · stdio (start a command)</option>
              <option value="http">Remote · Streamable HTTP (URL)</option>
            </select>
          </div>

          {form.transport === "stdio" ? (
            <>
              <div>
                <label htmlFor="mcp-command" className="label-mono mb-1.5 block">
                  Command
                </label>
                <Input
                  id="mcp-command"
                  value={form.command}
                  onChange={(e) => patch({ command: e.target.value })}
                  placeholder="node"
                  className="font-mono text-[12.5px]"
                />
              </div>
              <div>
                <label htmlFor="mcp-args" className="label-mono mb-1.5 block">
                  Arguments (one per line)
                </label>
                <Textarea
                  id="mcp-args"
                  value={argsText}
                  onChange={(e) => setArgsText(e.target.value)}
                  rows={3}
                  placeholder={"C:\\path\\to\\server.mjs"}
                  className="font-mono text-[12.5px]"
                />
                <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">
                  The command starts in Sollstice's MCP data folder for this server. The folder path is also available to the
                  server as SOLLSTICE_MCP_DATA.
                </p>
              </div>
            </>
          ) : (
            <>
              <div>
                <label htmlFor="mcp-url" className="label-mono mb-1.5 block">
                  Server URL
                </label>
                <Input
                  id="mcp-url"
                  value={form.url}
                  onChange={(e) => patch({ url: e.target.value })}
                  placeholder="https://example.com/mcp"
                  className="font-mono text-[12.5px]"
                />
              </div>
              <div>
                <label htmlFor="mcp-auth-header" className="label-mono mb-1.5 block">
                  Auth header name
                </label>
                <Input
                  id="mcp-auth-header"
                  value={form.auth_header}
                  onChange={(e) => patch({ auth_header: e.target.value })}
                  placeholder="Authorization"
                  className="font-mono text-[12.5px]"
                />
                <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">
                  Used only if you save a token on the server card after adding it. The token goes to Windows Credential
                  Manager, never to settings.json.
                </p>
              </div>
            </>
          )}

          <div className="flex items-start justify-between gap-4 rounded-xl border border-border/70 bg-background/40 px-3 py-2.5">
            <div className="min-w-0">
              <p className="text-[12px] font-medium text-foreground">Trust read-only tools</p>
              <p className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
                Skip approval only for tools the server declares read-only. Change this later on the server card.
              </p>
            </div>
            <Switch
              size="sm"
              className="mt-0.5"
              checked={form.trust_read_only}
              onCheckedChange={(value) => patch({ trust_read_only: value })}
              aria-label="Trust read-only tools"
            />
          </div>

          <DialogFooter>
            <Button type="button" variant="ghost" onClick={() => onOpenChange(false)} disabled={saving}>
              Cancel
            </Button>
            <Button type="submit" disabled={saving || !form.name.trim()}>
              {saving && <Loader2 className="size-4 animate-spin" />}
              {editing ? "Save changes" : "Add server"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

export function PluginsPage() {
  const status = useStore((s) => s.pluginsStatus);
  const loading = useStore((s) => s.pluginsLoading);
  const refreshPlugins = useStore((s) => s.refreshPlugins);
  const installExamplePlugin = useStore((s) => s.installExamplePlugin);
  const addExampleMcpServer = useStore((s) => s.addExampleMcpServer);
  const uninstallPlugin = useStore((s) => s.uninstallPlugin);
  const removeMcpServer = useStore((s) => s.removeMcpServer);
  const pushToast = useStore((s) => s.pushToast);

  const [installOpen, setInstallOpen] = useState(false);
  const [mcpForm, setMcpForm] = useState<{ open: boolean; editing: McpServerInfo | null }>({ open: false, editing: null });
  const [removingPlugin, setRemovingPlugin] = useState<PluginInfo | null>(null);
  const [removingServer, setRemovingServer] = useState<McpServerInfo | null>(null);
  const [exampleBusy, setExampleBusy] = useState<"plugin" | "mcp" | null>(null);

  useEffect(() => {
    void refreshPlugins(true);
  }, [refreshPlugins]);

  const installExample = async () => {
    if (exampleBusy) return;
    setExampleBusy("plugin");
    const ok = await installExamplePlugin();
    setExampleBusy(null);
    if (ok) pushToast("Example plugin installed. Approve its permissions to start it.", "success");
  };

  const addExampleServer = async () => {
    if (exampleBusy) return;
    setExampleBusy("mcp");
    const ok = await addExampleMcpServer();
    setExampleBusy(null);
    if (ok) pushToast("Example MCP server added. Write tools still ask for approval each time.", "success");
  };

  const plugins = status?.plugins ?? [];
  const servers = status?.mcp_servers ?? [];

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <PageHeader
        eyebrow="Extend"
        title="Plugins"
        description="Add capabilities with plugins and MCP servers without changing Sollstice. New plugins stay off until you enable them and approve their permissions."
        actions={
          <>
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={() => void refreshPlugins(true)}
              disabled={loading}
            >
              <RefreshCw className={cn("size-3.5", loading && "animate-spin")} /> Refresh status
            </Button>
            <Button type="button" size="sm" variant="outline" onClick={() => setInstallOpen(true)}>
              <FolderOpen className="size-3.5" /> Install from folder
            </Button>
            <Button type="button" size="sm" onClick={() => void installExample()} disabled={exampleBusy !== null}>
              {exampleBusy === "plugin" ? <Loader2 className="size-3.5 animate-spin" /> : <PackagePlus className="size-3.5" />}
              Add example plugin
            </Button>
          </>
        }
      />

      <div className="scrollbar-thin min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[980px] space-y-6 px-8 py-6">
          <section className="rounded-2xl border border-border bg-card p-5">
            <div className="grid gap-4 sm:grid-cols-3">
              <div className="rounded-xl border border-border/70 bg-background/40 px-4 py-3">
                <p className="label-mono text-[10px]">Plugin tools available</p>
                <p className="mt-1 font-display text-[24px] font-semibold leading-none text-foreground">
                  {status?.plugin_tools_available ?? 0}
                </p>
                <p className="mt-1.5 text-[11.5px] text-muted-foreground">{plugins.length} plugin(s) installed</p>
              </div>
              <div className="rounded-xl border border-border/70 bg-background/40 px-4 py-3">
                <p className="label-mono text-[10px]">MCP tools available</p>
                <p className="mt-1 font-display text-[24px] font-semibold leading-none text-foreground">
                  {status?.mcp_tools_available ?? 0}
                </p>
                <p className="mt-1.5 text-[11.5px] text-muted-foreground">{servers.length} server(s) configured</p>
              </div>
              <div className="rounded-xl border border-border/70 bg-background/40 px-4 py-3">
                <p className="label-mono text-[10px]">Security model</p>
                <p className="mt-1 flex items-center gap-1.5 text-[12.5px] font-medium text-foreground">
                  <ShieldCheck className="size-4 text-success" /> Explicit permission, explicit approval
                </p>
                <p className="mt-1 text-[11.5px] leading-relaxed text-muted-foreground">You choose what runs and what the assistant may call.</p>
              </div>
            </div>
            <ul className="mt-4 space-y-1.5 text-[12px] leading-relaxed text-muted-foreground">
              <li className="flex items-start gap-2">
                <span className="mt-[7px] size-1 shrink-0 rounded-full bg-muted-foreground/60" />
                <span>
                  <span className="text-foreground/90">Separate processes.</span> Plugins and local MCP servers run as their own
                  processes, not inside Sollstice. Disabling or removing one stops it immediately.
                </span>
              </li>
              <li className="flex items-start gap-2">
                <span className="mt-[7px] size-1 shrink-0 rounded-full bg-muted-foreground/60" />
                <span>
                  <span className="text-foreground/90">No secrets shared.</span> Sollstice never sends plugins or MCP servers your
                  API keys, chat history, memories or settings. Remote MCP tokens are stored in Windows Credential Manager.
                </span>
              </li>
              <li className="flex items-start gap-2">
                <span className="mt-[7px] size-1 shrink-0 rounded-full bg-muted-foreground/60" />
                <span>
                  <span className="text-foreground/90">Permissions are approvals, not a sandbox.</span> Plugin code runs with
                  your Windows user rights, so install plugins from sources you trust. Tool calls go through the same
                  approval dialog as built-in tools.
                </span>
              </li>
            </ul>
          </section>

          <div>
            <SectionLabel
              right={
                <Button type="button" size="sm" variant="outline" onClick={() => setInstallOpen(true)}>
                  <FolderOpen className="size-3.5" /> Install from folder
                </Button>
              }
            >
              Installed plugins
            </SectionLabel>
            {!status && loading && (
              <div className="flex items-center justify-center gap-2 rounded-2xl border border-border bg-card/40 py-10 text-[12.5px] text-muted-foreground">
                <Loader2 className="size-4 animate-spin text-ember" /> Reading installed plugins…
              </div>
            )}
            {status && plugins.length === 0 && (
              <div className="rounded-2xl border border-dashed border-border bg-card/40 p-6 text-center">
                <Puzzle className="mx-auto size-6 text-muted-foreground/70" />
                <p className="mt-2 text-[13px] font-medium text-foreground">No plugins installed</p>
                <p className="mx-auto mt-1 max-w-lg text-[12px] leading-relaxed text-muted-foreground">
                  Plugins add AI tools, commands and settings without changing Sollstice. The example Notes plugin keeps local
                  notes in its own data folder and gives the assistant tools to list and add them.
                </p>
                <div className="mt-3 flex flex-wrap items-center justify-center gap-2">
                  <Button type="button" size="sm" onClick={() => void installExample()} disabled={exampleBusy !== null}>
                    {exampleBusy === "plugin" ? <Loader2 className="size-3.5 animate-spin" /> : <PackagePlus className="size-3.5" />}
                    Install example plugin
                  </Button>
                  <Button type="button" size="sm" variant="outline" onClick={() => setInstallOpen(true)}>
                    <FolderOpen className="size-3.5" /> Install from folder
                  </Button>
                </div>
              </div>
            )}
            {plugins.length > 0 && (
              <div className="space-y-4">
                {plugins.map((plugin) => (
                  <PluginCard key={plugin.id} plugin={plugin} onRemove={() => setRemovingPlugin(plugin)} />
                ))}
              </div>
            )}
          </div>

          <div>
            <SectionLabel
              right={
                <div className="flex items-center gap-2">
                  <Button type="button" size="sm" variant="outline" onClick={() => void addExampleServer()} disabled={exampleBusy !== null}>
                    {exampleBusy === "mcp" ? <Loader2 className="size-3.5 animate-spin" /> : <PackagePlus className="size-3.5" />}
                    Add example MCP server
                  </Button>
                  <Button type="button" size="sm" variant="outline" onClick={() => setMcpForm({ open: true, editing: null })}>
                    <Plus className="size-3.5" /> Add server
                  </Button>
                </div>
              }
            >
              MCP servers
            </SectionLabel>
            {servers.length === 0 ? (
              <div className="rounded-2xl border border-dashed border-border bg-card/40 p-6 text-center">
                <Server className="mx-auto size-6 text-muted-foreground/70" />
                <p className="mt-2 text-[13px] font-medium text-foreground">No MCP servers connected</p>
                <p className="mx-auto mt-1 max-w-lg text-[12px] leading-relaxed text-muted-foreground">
                  Connect Model Context Protocol servers to give the assistant their tools. Local servers run a command on
                  this PC over stdio; remote servers use Streamable HTTP with an optional token. The example server counts
                  words, extracts keywords and can write a Markdown report into its data folder.
                </p>
                <div className="mt-3 flex flex-wrap items-center justify-center gap-2">
                  <Button type="button" size="sm" onClick={() => void addExampleServer()} disabled={exampleBusy !== null}>
                    {exampleBusy === "mcp" ? <Loader2 className="size-3.5 animate-spin" /> : <PackagePlus className="size-3.5" />}
                    Add example MCP server
                  </Button>
                  <Button type="button" size="sm" variant="outline" onClick={() => setMcpForm({ open: true, editing: null })}>
                    <Plus className="size-3.5" /> Add server
                  </Button>
                </div>
              </div>
            ) : (
              <div className="space-y-4">
                {servers.map((server) => (
                  <McpServerCard
                    key={server.id}
                    server={server}
                    onEdit={() => setMcpForm({ open: true, editing: server })}
                    onRemove={() => setRemovingServer(server)}
                  />
                ))}
              </div>
            )}
          </div>

          <p className="px-1 pb-2 text-[11.5px] leading-relaxed text-muted-foreground/80">
            Developer documentation for plugin manifests, the plugin protocol, permissions and MCP setup is in{" "}
            <span className="font-mono">docs/PLUGINS.md</span>. The working examples live in{" "}
            <span className="font-mono">examples/plugin-notes</span> and <span className="font-mono">examples/mcp-word-tools</span>.
          </p>
        </div>
      </div>

      <InstallPluginDialog open={installOpen} onOpenChange={setInstallOpen} />
      <McpFormDialog
        open={mcpForm.open}
        editing={mcpForm.editing}
        onOpenChange={(open) => setMcpForm((current) => ({ open, editing: open ? current.editing : null }))}
      />

      <AlertDialog open={!!removingPlugin} onOpenChange={(open) => !open && setRemovingPlugin(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle className="font-display">Remove {removingPlugin?.name}?</AlertDialogTitle>
            <AlertDialogDescription>
              The plugin stops now, its folder is deleted from Sollstice's plugins folder and its saved plugin settings are
              removed. Data the plugin saved in its own data folder (for example its notes) is kept. This cannot be undone.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep it</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                const plugin = removingPlugin;
                setRemovingPlugin(null);
                if (plugin) void uninstallPlugin(plugin.id);
              }}
              className="bg-destructive text-white hover:bg-destructive/90"
            >
              Remove plugin
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      <AlertDialog open={!!removingServer} onOpenChange={(open) => !open && setRemovingServer(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle className="font-display">Remove {removingServer?.name}?</AlertDialogTitle>
            <AlertDialogDescription>
              The server is disconnected and removed from your list, and its saved token is deleted from Windows Credential
              Manager. Its data folder is kept. You can add it again at any time.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep it</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                const server = removingServer;
                setRemovingServer(null);
                if (server) void removeMcpServer(server.id);
              }}
              className="bg-destructive text-white hover:bg-destructive/90"
            >
              Remove server
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
