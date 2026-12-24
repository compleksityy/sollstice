import { useCallback, useEffect, useState, type ReactNode } from "react";
import {
  AlertTriangle,
  Check,
  Info,
  Link2,
  Loader2,
  Monitor,
  Power,
  QrCode,
  RefreshCw,
  ShieldCheck,
  Smartphone,
  Trash2,
  Wifi,
} from "lucide-react";
import { call, errorMessage } from "@/lib/api";
import type {
  MobileDeviceInfo,
  MobilePairingInfo,
  MobileSettings,
  MobileStatus,
} from "@/lib/types";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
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

type ConfirmAction = { kind: "revoke"; device: MobileDeviceInfo } | { kind: "disconnect" } | null;

function formatWhen(iso: string | null | undefined): string {
  if (!iso) return "never";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
}

function MobileCard({
  icon: Icon,
  title,
  description,
  children,
  actions,
}: {
  icon: typeof Smartphone;
  title: string;
  description?: string;
  children: ReactNode;
  actions?: React.ReactNode;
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
            {description && (
              <p className="mt-1 max-w-2xl text-[12.5px] leading-relaxed text-muted-foreground">{description}</p>
            )}
          </div>
        </div>
        {actions}
      </div>
      {children}
    </section>
  );
}

function Pill({ tone, children }: { tone: "ok" | "off" | "warn" | "danger"; children: ReactNode }) {
  const tones = {
    ok: "border-emerald-500/30 bg-emerald-500/10 text-emerald-400",
    off: "border-border bg-secondary text-muted-foreground",
    warn: "border-amber-500/30 bg-amber-500/10 text-amber-400",
    danger: "border-red-500/30 bg-red-500/10 text-red-400",
  };
  return (
    <span className={cn("inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-1 text-[10.5px] font-medium", tones[tone])}>
      {children}
    </span>
  );
}

export function MobileAccessPanel({
  mobile,
  savedMobile,
  patchMobile,
  onSave,
  pushToast,
}: {
  mobile: MobileSettings;
  savedMobile: MobileSettings;
  patchMobile: (patch: Partial<MobileSettings>) => void;
  onSave: () => Promise<boolean>;
  pushToast: (text: string, tone?: "success" | "error" | "info") => void;
}) {
  const [status, setStatus] = useState<MobileStatus | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [pairing, setPairing] = useState<MobilePairingInfo | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [busy, setBusy] = useState<"save" | "pair" | "cancel" | "revoke" | "disconnect" | "refresh" | null>(null);
  const [confirm, setConfirm] = useState<ConfirmAction>(null);

  const dirty = JSON.stringify(mobile) !== JSON.stringify(savedMobile);

  const refresh = useCallback(async () => {
    try {
      const next = await call<MobileStatus>("mobile_status");
      setStatus(next);
      setLoadError(null);
    } catch (e) {
      setLoadError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), 2000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  useEffect(() => {
    if (!pairing) return;
    const tick = window.setInterval(() => setNowMs(Date.now()), 500);
    return () => window.clearInterval(tick);
  }, [pairing]);

  const secondsLeft = pairing ? Math.max(0, Math.ceil((new Date(pairing.expires_at).getTime() - nowMs) / 1000)) : 0;

  useEffect(() => {
    if (pairing && secondsLeft <= 0) {
      setPairing(null);
      pushToast("The pairing code expired. Generate a new one to pair a device.", "info");
      void refresh();
    }
  }, [pairing, secondsLeft, pushToast, refresh]);

  const saveMobile = async () => {
    if (busy) return;
    setBusy("save");
    try {
      const saved = await onSave();
      if (saved) {
        setPairing(null);
        window.setTimeout(() => void refresh(), 350);
      }
    } finally {
      setBusy(null);
    }
  };

  const beginPairing = async () => {
    if (busy) return;
    setBusy("pair");
    try {
      const info = await call<MobilePairingInfo>("mobile_pairing_begin");
      setNowMs(Date.now());
      setPairing(info);
      void refresh();
    } catch (e) {
      pushToast(errorMessage(e), "error");
      void refresh();
    } finally {
      setBusy(null);
    }
  };

  const cancelPairing = async () => {
    if (busy) return;
    setBusy("cancel");
    try {
      const next = await call<MobileStatus>("mobile_pairing_cancel");
      setStatus(next);
      setPairing(null);
    } catch (e) {
      pushToast(errorMessage(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const revokeDevice = async (device: MobileDeviceInfo) => {
    if (busy) return;
    setBusy("revoke");
    try {
      const next = await call<MobileStatus>("mobile_device_revoke", { deviceId: device.id });
      setStatus(next);
      pushToast(`${device.name} was revoked and lost access immediately.`, "success");
      void refresh();
    } catch (e) {
      pushToast(errorMessage(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const disconnectAll = async () => {
    if (busy) return;
    setBusy("disconnect");
    try {
      const next = await call<MobileStatus>("mobile_disconnect_all");
      setStatus(next);
      pushToast("All mobile connections were closed. Paired devices can reconnect until you revoke them.", "success");
      window.setTimeout(() => void refresh(), 400);
    } catch (e) {
      pushToast(errorMessage(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const runConfirm = async () => {
    const action = confirm;
    setConfirm(null);
    if (!action) return;
    if (action.kind === "revoke") await revokeDevice(action.device);
    else await disconnectAll();
  };

  const running = !!status?.running;
  const connectedDevices = status?.devices.filter((d) => d.connected) ?? [];
  const statusLabel = running ? (status?.address ? `Listening on ${status.address}` : "Listening") : mobile.enabled ? "Not running" : "Off";
  const statusTone: "ok" | "off" | "warn" | "danger" = running ? "ok" : status?.last_error ? "danger" : mobile.enabled ? "warn" : "off";
  const bindMode = mobile.bind_mode;

  return (
    <>
      {/* Enable + server status */}
      <MobileCard
        icon={Power}
        title="Mobile Access"
        description="Let your paired iPhone connect to this PC over your private Tailscale network. The server listens only on a private address and never on the public internet."
        actions={
          <Pill tone={statusTone}>
            <span className={cn("size-1.5 rounded-full", running ? "bg-emerald-400" : statusTone === "danger" ? "bg-red-400" : "bg-muted-foreground")} />
            {statusLabel}
          </Pill>
        }
      >
        <div className="space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border/80 bg-background/30 px-3.5 py-3">
            <div className="flex items-start gap-3">
              <Smartphone className="mt-0.5 size-4 shrink-0 text-ember" strokeWidth={1.8} />
              <div>
                <div className="text-[13px] font-medium text-foreground">Allow mobile connections</div>
                <p className="mt-0.5 max-w-xl text-[11.5px] leading-relaxed text-muted-foreground">
                  Paired iPhones can chat with your local Ollama models, watch the Sollstice agent work, stream your screen and use your mouse and keyboard.
                </p>
              </div>
            </div>
            <Switch
              checked={mobile.enabled}
              onCheckedChange={(checked) => patchMobile({ enabled: checked })}
              aria-label="Enable Mobile Access"
            />
          </div>

          <div className="grid gap-4 sm:grid-cols-3">
            <div>
              <span className="label-mono mb-1.5 block text-[10px]">Network</span>
              <Select value={bindMode} onValueChange={(v) => patchMobile({ bind_mode: v as MobileSettings["bind_mode"] })}>
                <SelectTrigger className="h-10 w-full text-xs" aria-label="Mobile Access network">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="tailscale" className="text-xs">Tailscale (recommended)</SelectItem>
                  <SelectItem value="localhost" className="text-xs">Localhost (testing only)</SelectItem>
                  <SelectItem value="custom" className="text-xs">Custom private IP</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div>
              <label htmlFor="mobile-port" className="label-mono mb-1.5 block text-[10px]">
                Port
              </label>
              <Input
                id="mobile-port"
                type="number"
                min={1024}
                max={65535}
                value={mobile.port}
                onChange={(e) => {
                  const n = Number(e.target.value);
                  patchMobile({ port: Number.isFinite(n) && e.target.value !== "" ? Math.min(65535, Math.max(1024, Math.trunc(n))) : 48321 });
                }}
                className="h-10 font-mono text-xs"
              />
            </div>
            <div>
              <label htmlFor="mobile-addr" className="label-mono mb-1.5 block text-[10px]">
                Custom private IP
              </label>
              <Input
                id="mobile-addr"
                value={mobile.bind_addr}
                disabled={bindMode !== "custom"}
                onChange={(e) => patchMobile({ bind_addr: e.target.value })}
                placeholder="100.x.x.x or 192.168.x.x"
                maxLength={64}
                className="h-10 font-mono text-xs disabled:opacity-50"
              />
            </div>
          </div>

          {status && (
            <div
              className={cn(
                "flex items-start gap-3 rounded-xl border px-3.5 py-3 text-[12px] leading-relaxed",
                running
                  ? "border-emerald-500/25 bg-emerald-500/[0.05] text-foreground"
                  : status.last_error
                    ? "border-red-500/30 bg-red-500/[0.06] text-foreground"
                    : "border-border/80 bg-background/30 text-muted-foreground",
              )}
            >
              {running ? (
                <Wifi className="mt-0.5 size-4 shrink-0 text-emerald-400" strokeWidth={1.8} />
              ) : status.last_error ? (
                <AlertTriangle className="mt-0.5 size-4 shrink-0 text-red-400" strokeWidth={1.8} />
              ) : (
                <Info className="mt-0.5 size-4 shrink-0 text-muted-foreground" strokeWidth={1.8} />
              )}
              <div className="min-w-0">
                {running ? (
                  <>
                    <div className="font-medium text-foreground">
                      Mobile Access is listening on <span className="font-mono text-ember">{status.address}</span>
                    </div>
                    <p className="mt-0.5 text-muted-foreground">
                      {connectedDevices.length > 0
                        ? `${connectedDevices.length} paired ${connectedDevices.length === 1 ? "device is" : "devices are"} connected.`
                        : "No device is connected right now. Generate a pairing QR code below to connect the iPhone app."}
                    </p>
                  </>
                ) : status.last_error ? (
                  <>
                    <div className="font-medium text-foreground">Mobile Access could not start</div>
                    <p className="mt-0.5 text-muted-foreground">{status.last_error}</p>
                  </>
                ) : (
                  <p>
                    {status.enabled
                      ? "The server is enabled in saved settings but is not listening. Save again or check the log in Diagnostics."
                      : "Mobile Access is off. Turn it on, save, and the private server starts on this PC."}
                  </p>
                )}
              </div>
            </div>
          )}

          {dirty && (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-500/30 bg-amber-500/[0.06] px-3.5 py-3">
              <p className="text-[12px] text-foreground">Mobile Access settings have unsaved changes. Save to start, stop or rebind the server.</p>
              <Button type="button" size="sm" onClick={() => void saveMobile()} disabled={busy === "save"} className="h-8 gap-1.5 text-xs">
                {busy === "save" ? <Loader2 className="size-3.5 animate-spin" /> : <Check className="size-3.5" />}
                Save &amp; apply
              </Button>
            </div>
          )}

          <div className="rounded-xl border border-border/80 bg-background/30 px-3.5 py-3">
            <div className="flex items-start gap-2.5">
              <Link2 className="mt-0.5 size-4 shrink-0 text-ember" strokeWidth={1.8} />
              <div className="min-w-0 text-[12px] leading-relaxed">
                <div className="font-medium text-foreground">Tailscale status on this PC</div>
                {status?.tailscale.ip ? (
                  <p className="mt-0.5 text-muted-foreground">
                    Tailscale address <span className="font-mono text-foreground">{status.tailscale.ip}</span>. {status.tailscale.note}
                  </p>
                ) : (
                  <p className="mt-0.5 text-muted-foreground">
                    {status?.tailscale.note ??
                      "Checking for Tailscale… Install Tailscale on this PC and on the iPhone, sign in to the same tailnet, then start Mobile Access again."}
                  </p>
                )}
                <p className="mt-1 text-[11px] text-muted-foreground">
                  Tailscale is the recommended way to connect from another Wi-Fi network or mobile data. No port forwarding is needed and nothing is exposed to the public internet. For a local-only test on the same PC, choose Localhost.
                </p>
              </div>
            </div>
          </div>
        </div>
      </MobileCard>

      {/* Pairing */}
      <MobileCard
        icon={QrCode}
        title="Pair a new device"
        description="Create a temporary, single-use QR code. In Sollstice on the iPhone, open Pair a desktop and scan it. The code expires after two minutes and works once."
        actions={
          pairing ? (
            <Pill tone="warn">Expires in {Math.floor(secondsLeft / 60)}:{String(secondsLeft % 60).padStart(2, "0")}</Pill>
          ) : undefined
        }
      >
        {pairing ? (
          <div className="grid gap-5 sm:grid-cols-[260px_1fr]">
            <div className="mx-auto w-full max-w-[260px] rounded-2xl bg-white p-4 shadow-inner">
              <div className="[&>svg]:block [&>svg]:h-auto [&>svg]:w-full" dangerouslySetInnerHTML={{ __html: pairing.qr_svg }} />
            </div>
            <div className="min-w-0 space-y-3">
              <div>
                <div className="label-mono mb-1 text-[10px]">One-time pairing code</div>
                <div className="font-mono text-2xl font-semibold tracking-[0.18em] text-foreground">
                  {pairing.code.slice(0, 4)} {pairing.code.slice(4)}
                </div>
              </div>
              <dl className="grid grid-cols-[90px_1fr] gap-x-3 gap-y-1.5 text-[12px]">
                <dt className="text-muted-foreground">PC</dt>
                <dd className="truncate font-medium text-foreground">{pairing.server_name}</dd>
                <dt className="text-muted-foreground">Address</dt>
                <dd className="font-mono text-foreground">
                  {pairing.host}:{pairing.port}
                </dd>
                <dt className="text-muted-foreground">Expires</dt>
                <dd className="text-foreground">{formatWhen(pairing.expires_at)}</dd>
              </dl>
              <p className="text-[11.5px] leading-relaxed text-muted-foreground">
                Keep this QR code private. While it is on screen, anyone who can reach this PC on your private network and scan it could pair. It cannot be reused after one successful pairing.
              </p>
              <div className="flex flex-wrap gap-2">
                <Button type="button" variant="secondary" size="sm" onClick={() => void cancelPairing()} disabled={busy === "cancel"} className="h-8 gap-1.5 text-xs">
                  {busy === "cancel" ? <Loader2 className="size-3.5 animate-spin" /> : <RefreshCw className="size-3.5" />}
                  Cancel code
                </Button>
                <Button type="button" variant="ghost" size="sm" onClick={() => void beginPairing()} disabled={busy === "pair" || !running} className="h-8 gap-1.5 text-xs">
                  {busy === "pair" ? <Loader2 className="size-3.5 animate-spin" /> : <QrCode className="size-3.5" />}
                  New code
                </Button>
              </div>
            </div>
          </div>
        ) : (
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border/80 bg-background/30 px-3.5 py-3.5">
            <div className="min-w-0">
              <div className="text-[13px] font-medium text-foreground">
                {running ? "Ready to pair" : "The server must be running before pairing"}
              </div>
              <p className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">
                {running
                  ? status?.pairing_active
                    ? "A pairing code is already active. Generate a new one to replace it."
                    : "The QR code contains a private address for this PC, a port and a one-time code. No password is typed on the phone."
                  : "Turn on Mobile Access above and save. If Tailscale is selected, make sure Tailscale is installed and connected on this PC."}
              </p>
            </div>
            <Button type="button" size="sm" onClick={() => void beginPairing()} disabled={!running || busy === "pair"} className="h-9 gap-1.5 text-xs">
              {busy === "pair" ? <Loader2 className="size-3.5 animate-spin" /> : <QrCode className="size-3.5" />}
              Generate pairing QR code
            </Button>
          </div>
        )}
      </MobileCard>

      {/* Connected devices */}
      <MobileCard
        icon={Monitor}
        title="Paired devices"
        description="Each iPhone gets its own random device token. Tokens are stored only as a SHA-256 hash on this PC. A session that is unused for 30 days must pair again."
        actions={
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={() => setConfirm({ kind: "disconnect" })}
            disabled={(status?.connected_clients ?? 0) === 0 || busy === "disconnect"}
            className="h-8 gap-1.5 text-xs"
          >
            <Power className="size-3.5" />
            Disconnect all
          </Button>
        }
      >
        {status?.screen_streams && status.screen_streams.length > 0 && (
          <div className="mb-4 flex items-start gap-2.5 rounded-xl border border-amber-500/35 bg-amber-500/[0.07] px-3.5 py-3">
            <span className="relative mt-1 flex size-2 shrink-0">
              <span className="absolute inline-flex size-full animate-ping rounded-full bg-amber-400 opacity-70" />
              <span className="relative inline-flex size-2 rounded-full bg-amber-400" />
            </span>
            <div className="text-[12px] leading-relaxed">
              <div className="font-medium text-foreground">Screen is being streamed right now</div>
              <p className="mt-0.5 text-muted-foreground">
                {status.screen_streams
                  .map((s) => `${s.device_name} is viewing ${s.monitor === null ? "the active display" : `monitor ${s.monitor + 1}`} at ${s.fps} fps`)
                  .join(" · ")}
                . Frames are sent in memory only and are never recorded or saved.
              </p>
            </div>
          </div>
        )}

        {!status ? (
          <div className="flex items-center gap-2 py-4 text-[12px] text-muted-foreground">
            <Loader2 className="size-3.5 animate-spin" /> Loading devices…
          </div>
        ) : loadError ? (
          <div className="rounded-xl border border-red-500/30 bg-red-500/[0.06] px-3.5 py-3 text-[12px] text-foreground">
            {loadError}
          </div>
        ) : status.devices.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-border px-4 py-8 text-center">
            <Smartphone className="size-6 text-muted-foreground" strokeWidth={1.6} />
            <div className="text-[13px] font-medium text-foreground">No devices paired yet</div>
            <p className="max-w-sm text-[11.5px] leading-relaxed text-muted-foreground">
              Generate a pairing QR code above, then scan it with the Sollstice iPhone app.
            </p>
          </div>
        ) : (
          <ul className="space-y-2">
            {status.devices.map((device) => (
              <li
                key={device.id}
                className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border/80 bg-background/30 px-3.5 py-3"
              >
                <div className="flex min-w-0 items-start gap-3">
                  <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border border-border bg-secondary text-foreground">
                    <Smartphone className="size-4" strokeWidth={1.8} />
                  </span>
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="truncate text-[13px] font-medium text-foreground">{device.name}</span>
                      <span className="label-mono text-[9.5px] text-muted-foreground">{device.platform.toUpperCase()}</span>
                      {device.connected ? (
                        <Pill tone="ok">Connected</Pill>
                      ) : device.expired ? (
                        <Pill tone="danger">Session expired</Pill>
                      ) : (
                        <Pill tone="off">Offline</Pill>
                      )}
                    </div>
                    <p className="mt-1 text-[11.5px] text-muted-foreground">
                      Paired {formatWhen(device.created_at)} · Last seen {formatWhen(device.last_seen)}
                    </p>
                  </div>
                </div>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  onClick={() => setConfirm({ kind: "revoke", device })}
                  disabled={busy === "revoke"}
                  className="h-8 gap-1.5 text-xs text-red-400 hover:bg-red-500/10 hover:text-red-300"
                >
                  <Trash2 className="size-3.5" />
                  Revoke
                </Button>
              </li>
            ))}
          </ul>
        )}
        <p className="mt-3 text-[11px] leading-relaxed text-muted-foreground">
          Revoking a device deletes its token immediately, closes its live connections and stops any AI task it started. "Disconnect all" only closes live connections; paired devices can reconnect until you revoke them.
        </p>
      </MobileCard>

      {/* Activity */}
      <MobileCard
        icon={RefreshCw}
        title="Recent connection activity"
        description="Pairings, connections, screen streams, approvals and revocations on this PC. Times are local to this computer."
        actions={
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => {
              setBusy("refresh");
              void refresh().finally(() => setBusy(null));
            }}
            disabled={busy === "refresh"}
            className="h-8 gap-1.5 text-xs"
          >
            <RefreshCw className={cn("size-3.5", busy === "refresh" && "animate-spin")} />
            Refresh
          </Button>
        }
      >
        {!status || status.activity.length === 0 ? (
          <p className="rounded-xl border border-dashed border-border px-3.5 py-5 text-center text-[12px] text-muted-foreground">
            No mobile activity yet. Events appear here when the server starts and when a device pairs, connects or streams.
          </p>
        ) : (
          <ul className="scrollbar-thin max-h-[320px] space-y-1.5 overflow-y-auto pr-1">
            {status.activity.slice(0, 24).map((entry) => (
              <li key={entry.id} className="flex items-start gap-3 rounded-lg px-2 py-1.5 text-[12px]">
                <span
                  className={cn(
                    "mt-1.5 size-1.5 shrink-0 rounded-full",
                    entry.kind === "error" || entry.kind === "revoke"
                      ? "bg-red-400"
                      : entry.kind === "screen" || entry.kind === "pairing"
                        ? "bg-amber-400"
                        : entry.kind === "connected" || entry.kind === "pair"
                          ? "bg-emerald-400"
                          : "bg-muted-foreground/60",
                  )}
                />
                <div className="min-w-0 flex-1">
                  <p className="leading-snug text-foreground">{entry.message}</p>
                  <p className="mt-0.5 text-[10.5px] text-muted-foreground">{formatWhen(entry.at)}</p>
                </div>
              </li>
            ))}
          </ul>
        )}
      </MobileCard>

      {/* Security notes */}
      <MobileCard icon={ShieldCheck} title="How Mobile Access stays private">
        <div className="grid gap-3 sm:grid-cols-2">
          {[
            {
              title: "Private network only",
              body: "The listener binds only to Tailscale, localhost or a private IP. Public addresses are refused, so Ollama and desktop control are never exposed to the internet.",
            },
            {
              title: "Hashed device tokens",
              body: "Each paired iPhone has its own random 256-bit token, sent as a Bearer token and stored on the PC only as a SHA-256 hash in the Sollstice app data folder.",
            },
            {
              title: "Temporary, single-use pairing",
              body: "Pairing codes are 8 digits, expire after 2 minutes, work once and are cancelled after repeated wrong guesses, so a stale QR code cannot be reused.",
            },
            {
              title: "Immediate revocation",
              body: "Revoking a device removes its token at once, closes its event and screen sockets and cancels AI runs it started. Active sessions expire after 30 days of no use.",
            },
            {
              title: "AI safety is unchanged",
              body: "Agent tool calls from the phone still use Sollstice's approval gate and Privacy confirmations. Nothing destructive is approved automatically, and approvals appear on the desktop and the phone.",
            },
            {
              title: "No silent recording",
              body: "Screen frames exist only in memory, are sent only while the phone asks for them, and are never saved. Capture obeys Privacy → Allow screen capture and skips Windows security screens.",
            },
          ].map((item) => (
            <div key={item.title} className="rounded-xl border border-border/80 bg-background/30 px-3.5 py-3">
              <div className="flex items-center gap-2 text-[12.5px] font-medium text-foreground">
                <ShieldCheck className="size-3.5 text-ember" strokeWidth={1.8} />
                {item.title}
              </div>
              <p className="mt-1 text-[11.5px] leading-relaxed text-muted-foreground">{item.body}</p>
            </div>
          ))}
        </div>
        <p className="mt-3 text-[11px] leading-relaxed text-muted-foreground">
          Traffic is encrypted by Tailscale's WireGuard tunnel between the iPhone and this PC. Mobile Access itself serves plain HTTP on the private tailnet address; do not use the Custom IP option on an untrusted network. Taking manual control (tap, drag, scroll, typing or a key press) stops any running AI task before the input is sent.
        </p>
      </MobileCard>

      <AlertDialog open={!!confirm} onOpenChange={(open) => !open && busy === null && setConfirm(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle className="font-display">
              {confirm?.kind === "revoke" ? `Revoke ${confirm.device.name}?` : "Disconnect all mobile devices?"}
            </AlertDialogTitle>
            <AlertDialogDescription>
              {confirm?.kind === "revoke"
                ? "This removes the device token immediately. Live connections from this device close, any AI task it started stops, and it must scan a new QR code to connect again."
                : "Every live mobile connection and screen stream closes now. Paired devices stay paired and can reconnect later until you revoke them."}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={busy !== null}>Cancel</AlertDialogCancel>
            <AlertDialogAction
              onClick={(e) => {
                e.preventDefault();
                void runConfirm();
              }}
              className="bg-destructive text-white hover:bg-destructive/90"
            >
              {busy === "revoke" || busy === "disconnect" ? <Loader2 className="size-3.5 animate-spin" /> : confirm?.kind === "revoke" ? <Trash2 className="size-3.5" /> : <Power className="size-3.5" />}
              {confirm?.kind === "revoke" ? "Revoke device" : "Disconnect all"}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
