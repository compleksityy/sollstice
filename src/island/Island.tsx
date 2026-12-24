import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import {
  AlertTriangle,
  AppWindow,
  AudioLines,
  Check,
  ChevronDown,
  ChevronUp,
  EyeOff,
  History,
  Info,
  Loader2,
  Mic,
  Minus,
  MousePointerClick,
  Radio,
  ScanEye,
  Square,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { call, emitEvent, on } from "@/lib/api";
import { prettyShortcut } from "@/lib/format";
import type {
  IslandActionEvent,
  IslandControlEvent,
  IslandPhase,
  IslandState,
  OverlayGeometry,
  Settings,
} from "@/lib/types";
import "./island.css";

const EMPTY: IslandState = {
  phase: "idle",
  listening: false,
  finalizing: false,
  mode: null,
  partial: "",
  command: "",
  response: "",
  responseStreaming: false,
  speaking: false,
  canInterrupt: false,
  canStopTask: false,
  task: null,
  plan: null,
  error: null,
  notice: null,
  continuous: false,
  observing: false,
  observationPaused: false,
  control: null,
  voiceOnly: false,
  ttsEnabled: true,
  conversationId: null,
  conversationTitle: "New conversation",
  history: [],
  updatedAt: 0,
  opacity: 96,
  animations: "full",
  autoCollapse: true,
  autoCollapseSeconds: 8,
};

const ACTIVE_PHASES: IslandPhase[] = ["listening", "transcribing", "thinking", "speaking", "executing"];

function phaseLabel(s: IslandState): string {
  switch (s.phase) {
    case "listening":
      if (s.mode === "hold") return "Listening — hold to talk";
      if (s.mode === "continuous") return "Listening — continuous conversation";
      if (s.mode === "toggle") return "Listening — press again to send";
      return "Listening…";
    case "transcribing":
      return "Transcribing…";
    case "thinking":
      return s.responseStreaming ? "Writing a reply…" : "Thinking…";
    case "speaking":
      return s.responseStreaming ? "Speaking while writing…" : "Speaking";
    case "executing":
      if (s.plan && s.plan.status === "running") return `Step ${Math.min(s.plan.done + 1, s.plan.total)} of ${s.plan.total}: ${s.plan.goal}`;
      return s.task ? `Running ${s.task.name}` : "Working on a task…";
    case "error":
      return "Something went wrong";
    default:
      if (s.continuous) return "Continuous conversation — waiting";
      return "Ready";
  }
}

function listeningHint(s: IslandState): string {
  if (s.finalizing) return "Finishing the transcription…";
  if (s.mode === "hold") return "Speak now. Release either key to send.";
  if (s.mode === "continuous") return "Speak now. Pause when you finish a sentence.";
  if (s.mode === "toggle") return "Speak now. Pause or press the shortcut again to send.";
  return "Speak now. Sollstice stops when you pause.";
}

function PhaseIcon({ phase }: { phase: IslandPhase }) {
  switch (phase) {
    case "listening":
    case "transcribing":
      return <Mic className="island-ico" />;
    case "thinking":
    case "executing":
      return <Loader2 className="island-ico island-spin" />;
    case "speaking":
      return <Volume2 className="island-ico" />;
    case "error":
      return <AlertTriangle className="island-ico" />;
    default:
      return <AudioLines className="island-ico" />;
  }
}

function Equalizer({ bars = 16 }: { bars?: number }) {
  return (
    <span className="island-eq" aria-hidden="true">
      {Array.from({ length: bars }).map((_, i) => (
        <i key={i} style={{ animationDelay: `${(i % 8) * 0.085}s`, height: `${28 + ((i * 37) % 62)}%` }} />
      ))}
    </span>
  );
}

// The overlay window is clamped by Rust to the monitor height minus a small
// edge margin. Keep the panel below the screen work area so the footer and the
// history list stay reachable on short displays or high display scaling: when
// the content is taller, the panel itself scrolls instead of being clipped.
function islandPanelMaxHeight(): number {
  const avail = typeof window === "undefined" ? 0 : (window.screen?.availHeight ?? 0);
  return avail > 240 ? Math.max(220, Math.floor(avail - 28)) : 0;
}

export default function Island() {
  const [snap, setSnap] = useState<IslandState>(EMPTY);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [panelMaxHeight, setPanelMaxHeight] = useState<number>(() => islandPanelMaxHeight());
  const [historyOpen, setHistoryOpen] = useState(false);
  const [lastActivity, setLastActivity] = useState(Date.now());
  // Fullscreen handling. While a fullscreen window is in front the collapsed
  // opener steps aside: it fades and lifts away, then the native window is
  // hidden so it cannot catch clicks. It returns the same way when fullscreen
  // ends or when the user opens the island on purpose.
  const [fullscreen, setFullscreen] = useState(false);
  const [fsReady, setFsReady] = useState(false);
  const [peek, setPeek] = useState(false); // explicitly shown (tray, Settings) while fullscreen
  const [fsOut, setFsOut] = useState(false); // faded out or animating out
  const fitRef = useRef<HTMLDivElement | null>(null);
  const responseRef = useRef<HTMLParagraphElement | null>(null);
  const lastViewRef = useRef<{ view: string; height: number }>({ view: "", height: -1 });
  const expandedRef = useRef(expanded);
  const fullscreenRef = useRef(fullscreen);
  const fsReadyRef = useRef(false);
  const nativeHiddenRef = useRef(false); // the overlay window is hidden by fullscreen handling
  const dismissingRef = useRef(false); // the closing animation is running
  const dismissFromPanelRef = useRef(false); // the running close started from an expanded panel
  const closeTimerRef = useRef(0);
  const revealTimerRef = useRef(0);
  const closeIslandRef = useRef<() => void>(() => {});
  expandedRef.current = expanded;
  fullscreenRef.current = fullscreen;

  const phase = snap.phase;
  const opacity = Math.max(0.4, Math.min(1, (settings?.overlay.opacity ?? snap.opacity)/100));
  const animations = settings?.overlay.animations ?? snap.animations;

  const requestView = useCallback((wantExpanded: boolean, wantHistory: boolean, height?: number) => {
    // Wait for the first fullscreen reading so the opener does not flash over
    // a fullscreen app at start-up, and never show the collapsed opener while
    // a fullscreen window is in front (the fullscreen effect owns it then).
    if (!fsReadyRef.current) return;
    if (!wantExpanded && fullscreenRef.current) return;
    const view = !wantExpanded ? "collapsed" : wantHistory ? "history" : "expanded";
    const target = view === "collapsed" ? 0 : Math.round(height ?? (view === "history" ? 470 : 264));
    const last = lastViewRef.current;
    if (last.view === view && Math.abs(last.height - target) < 2) return;
    lastViewRef.current = { view, height: target };
    void call<OverlayGeometry>("overlay_set_view", {
      view,
      height: view === "collapsed" ? null : target,
    }).catch(() => {});
  }, []);

  useEffect(() => {
    const update = () => setPanelMaxHeight(islandPanelMaxHeight());
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);

  // ---- mount: listeners and first settings ----
  useEffect(() => {
    document.documentElement.classList.add("overlay-window");
    let disposed = false;
    const offs: Array<() => void> = [];
    void (async () => {
      try {
        const s = await call<Settings>("get_settings");
        if (!disposed) setSettings(s);
      } catch {
        /* keep defaults */
      }
      try {
        const active = await call<boolean>("overlay_foreground_fullscreen");
        if (!disposed && active !== fullscreenRef.current) {
          fullscreenRef.current = active;
          setFullscreen(active);
        }
      } catch {
        /* keep defaults */
      }
      if (!disposed) {
        fsReadyRef.current = true;
        setFsReady(true);
      }
      const registered = await Promise.all([
        on<IslandState>("island:state", (p) => {
          if (disposed) return;
          setSnap((prev) => ({ ...prev, ...p }));
        }),
        on<Settings>("settings:updated", (p) => {
          if (disposed) return;
          setSettings(p);
          // Re-read the foreground state: this settings change may have shown
          // or hidden the overlay.
          void call<boolean>("overlay_foreground_fullscreen")
            .then((v) => {
              if (disposed || v === fullscreenRef.current) return;
              fullscreenRef.current = v;
              setFullscreen(v);
            })
            .catch(() => {});
        }),
        on<boolean>("island:fullscreen", (p) => {
          if (disposed) return;
          fullscreenRef.current = p;
          setFullscreen(p);
        }),
        on<null>("island:reveal", () => {
          // The tray or Settings asked for the opener on purpose while a
          // fullscreen window is in front. Before the first fullscreen reading
          // the window may have been kept hidden at start-up without the
          // frontend knowing; mark it so the reveal effect shows it.
          if (disposed) return;
          if (!fsReadyRef.current) nativeHiddenRef.current = true;
          setPeek(true);
        }),
        on<IslandControlEvent>("island:control", (p) => {
          if (disposed) return;
          if (p.action === "open-island") {
            if (expandedRef.current) {
              if (dismissingRef.current) {
                // Pressed again while the panel is fading out: keep it open.
                dismissingRef.current = false;
                if (closeTimerRef.current) {
                  window.clearTimeout(closeTimerRef.current);
                  closeTimerRef.current = 0;
                }
                setFsOut(false);
                setHistoryOpen(false);
                setPeek(false);
              } else {
                // A completed close is routed through closeIsland so that in
                // fullscreen the panel itself fades out before the window hides.
                closeIslandRef.current();
              }
            } else {
              setHistoryOpen(false);
              setPeek(false);
              setExpanded(true);
            }
            setLastActivity(Date.now());
          } else if (p.action === "open-history") {
            setPeek(false);
            setExpanded(true);
            setHistoryOpen(true);
            setLastActivity(Date.now());
          }
        }),
      ]);
      if (disposed) registered.forEach((u) => u());
      else offs.push(...registered);
    })();
    return () => {
      disposed = true;
      window.clearTimeout(closeTimerRef.current);
      window.clearTimeout(revealTimerRef.current);
      offs.forEach((u) => u());
    };
  }, []);

  // ---- activity opens the island; idle lets the auto-collapse timer run ----
  useEffect(() => {
    if (snap.updatedAt === 0) return;
    setLastActivity(Date.now());
    if (ACTIVE_PHASES.includes(phase) || phase === "error") {
      // Activity opens the island even over a fullscreen app.
      setPeek(false);
      setExpanded(true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [snap.updatedAt]);

  // ---- fullscreen: fade the opener away, then hide the native window ----
  const startDismiss = useCallback(() => {
    if (dismissingRef.current || nativeHiddenRef.current) return;
    dismissingRef.current = true;
    dismissFromPanelRef.current = expandedRef.current;
    setFsOut(true);
    // Keep the timer slightly longer than the CSS transition it waits for.
    const ms = animations === "off" ? 0 : animations === "subtle" ? 140 : 240;
    window.clearTimeout(closeTimerRef.current);
    closeTimerRef.current = window.setTimeout(() => {
      closeTimerRef.current = 0;
      dismissingRef.current = false;
      nativeHiddenRef.current = true;
      // Hide the native window only once the closing animation has finished,
      // so it never pops away mid-fade and cannot catch clicks when hidden.
      lastViewRef.current = { view: "", height: -1 };
      void call<OverlayGeometry>("overlay_set_view", { view: "hidden", height: null, show: false }).catch(() => {});
      // Swap an expanded panel for the collapsed pill only now, while the
      // window is invisible, so the panel itself is what fades out.
      if (expandedRef.current) setExpanded(false);
      setHistoryOpen(false);
      dismissFromPanelRef.current = false;
    }, ms);
  }, [animations]);

  const closeIsland = useCallback(() => {
    setHistoryOpen(false);
    setPeek(false);
    if (fullscreenRef.current) startDismiss();
    else setExpanded(false);
  }, [startDismiss]);
  closeIslandRef.current = closeIsland;

  // A peek (tray "Show island" / Settings) over a fullscreen app is brief:
  // the opener shows, then steps away again after the auto-collapse delay
  // unless the panel is opened.
  useEffect(() => {
    if (!fullscreen || !peek || expanded) return;
    const timer = window.setTimeout(() => setPeek(false), Math.max(3, snap.autoCollapseSeconds) * 1000);
    return () => window.clearTimeout(timer);
  }, [fullscreen, peek, expanded, snap.autoCollapseSeconds]);

  useEffect(() => {
    const closing = dismissingRef.current;
    const hidden = nativeHiddenRef.current;
    // The island wants to be on screen when fullscreen is off, when the user
    // peeked it (tray, Settings) or when the panel itself is open.
    const wantOpen = !fullscreen || peek || expanded;
    if (wantOpen) {
      // A close that started from an expanded panel (collapse click or
      // auto-collapse) runs to completion; everything else reveals the island
      // (fullscreen ended, the user peeked it, or the panel was opened again
      // while the opener was still fading out).
      if (closing && dismissFromPanelRef.current && !peek && fullscreen) return;
      // Leave fullscreen "peek" once fullscreen ends.
      if (!fullscreen && peek) setPeek(false);
      if (!closing && !hidden && !fsOut) return;
      // Reveal: cancel a pending close and show the native window first while
      // the content is still transparent; the CSS transition then brings it in.
      if (closeTimerRef.current) {
        window.clearTimeout(closeTimerRef.current);
        closeTimerRef.current = 0;
      }
      dismissingRef.current = false;
      nativeHiddenRef.current = false;
      if (revealTimerRef.current) {
        window.clearTimeout(revealTimerRef.current);
        revealTimerRef.current = 0;
      }
      if (!hidden) {
        setFsOut(false);
        return;
      }
      const view = expanded ? (historyOpen ? "history" : "expanded") : "collapsed";
      const height = view === "collapsed" ? null : historyOpen ? 470 : 264;
      lastViewRef.current = { view, height: height ?? 0 };
      void call<OverlayGeometry>("overlay_set_view", { view, height, show: true }).catch(() => {});
      revealTimerRef.current = window.setTimeout(() => {
        revealTimerRef.current = 0;
        setFsOut(false);
      }, animations === "off" ? 0 : 50);
      return () => {
        if (revealTimerRef.current) {
          window.clearTimeout(revealTimerRef.current);
          revealTimerRef.current = 0;
        }
      };
    }
    // fullscreen, no peek, collapsed: fade the opener away and hide it.
    if (!closing && !hidden) startDismiss();
  }, [fullscreen, expanded, historyOpen, peek, fsOut, animations, startDismiss]);

  // Keep the newest streamed words in view inside the scrolling reply card;
  // a finished reply starts at its top.
  useEffect(() => {
    const el = responseRef.current;
    if (!el) return;
    el.scrollTop = snap.responseStreaming ? el.scrollHeight : 0;
  }, [snap.response, snap.responseStreaming]);

  // ---- size requests ----
  useLayoutEffect(() => {
    requestView(expanded, historyOpen);
  }, [expanded, historyOpen, requestView, fsReady]);

  useEffect(() => {
    if (!expanded) return;
    const el = fitRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    let raf = 0;
    const measure = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        const h = Math.ceil(el.getBoundingClientRect().height);
        if (h > 60) requestView(true, historyOpen, h + 2);
      });
    };
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    measure();
    return () => {
      cancelAnimationFrame(raf);
      observer.disconnect();
    };
  }, [expanded, historyOpen, requestView]);

  // ---- auto collapse ----
  useEffect(() => {
    if (!expanded) return;
    if (historyOpen) return;
    if (!snap.autoCollapse) return;
    if (snap.continuous || ACTIVE_PHASES.includes(phase) || snap.speaking) return;
    const ms = Math.max(3, snap.autoCollapseSeconds) * 1000;
    const remaining = Math.max(1200, ms - (Date.now() - lastActivity));
    const timer = window.setTimeout(() => {
      // In fullscreen this fades the panel out and then hides the opener.
      closeIslandRef.current();
    }, remaining);
    return () => window.clearTimeout(timer);
  }, [expanded, historyOpen, snap.autoCollapse, snap.autoCollapseSeconds, snap.continuous, snap.speaking, phase, lastActivity]);

  const act = useCallback((action: IslandActionEvent["action"]) => {
    setLastActivity(Date.now());
    void emitEvent("island:action", { action });
  }, []);

  const expand = () => {
    setPeek(false);
    setExpanded(true);
    setLastActivity(Date.now());
  };
  const collapse = () => closeIsland();
  const toggleHistory = () => {
    setHistoryOpen((v) => !v);
    setExpanded(true);
    setLastActivity(Date.now());
  };

  const holdLabel = useMemo(
    () => prettyShortcut(settings?.shortcuts.hold_to_talk || "Ctrl+Alt"),
    [settings?.shortcuts.hold_to_talk],
  );
  const continuousLabel = useMemo(
    () => prettyShortcut(settings?.shortcuts.continuous_conversation || "Ctrl+Win"),
    [settings?.shortcuts.continuous_conversation],
  );

  const rootClass = `island-root island-anim-${animations} phase-${phase}`;
  // While dismissed for fullscreen the root fades and lifts away; CSS
  // transitions between this style and the normal one.
  const rootStyle: CSSProperties = {
    ...(fsOut ? { opacity: 0, transform: "translateY(-10px) scale(0.94)" } : { opacity }),
    ...(panelMaxHeight ? ({ "--island-max-h": `${panelMaxHeight}px` } as CSSProperties) : {}),
  };

  // ---- collapsed ----
  if (!expanded) {
    return (
      <div className={rootClass} style={rootStyle} data-anim={animations}>
        <div className="island-collapsed-wrap">
          <button
            type="button"
            className={`island-collapsed phase-${phase}`}
            onClick={expand}
            aria-label={`Open Sollstice island. ${phaseLabel(snap)}`}
            title={`${phaseLabel(snap)} · click or press ${prettyShortcut(settings?.shortcuts.open_island || "Ctrl+Alt+Space")}`}
          >
            {(phase === "listening" || phase === "transcribing") && <span className="island-collapsed-ring" aria-hidden="true" />}
            <img src="/brand/sollstice-mark-tile.svg" alt="" className="island-logo" draggable={false} />
            {phase === "speaking" && (
              <span className="island-mini-bars" aria-hidden="true">
                <i />
                <i />
                <i />
              </span>
            )}
            {(phase === "listening" || phase === "transcribing") && <span className="island-live-dot" aria-hidden="true" />}
            {phase === "error" && <span className="island-err-dot" aria-hidden="true" />}
            {snap.continuous && phase === "idle" && <span className="island-cont-dot" aria-hidden="true" />}
          </button>
        </div>
      </div>
    );
  }

  const isListeningPhase = phase === "listening" || phase === "transcribing";
  const showResponse = !!snap.response && !isListeningPhase;
  const mode = snap.mode;
  const micOn = snap.listening;

  return (
    <div className={rootClass} style={rootStyle} data-anim={animations}>
      <div className="island-fit" ref={fitRef}>
        <div className={`island-panel phase-${phase}`} role="region" aria-label="Sollstice assistant">
          <header className="island-head">
            <button type="button" className="island-brand" onClick={() => act("open-main")} title="Open the Sollstice window">
              <img src="/brand/sollstice-mark-tile.svg" alt="" className="island-brand-logo" draggable={false} />
              <span className="island-brand-text">
                <strong>Sollstice</strong>
                <span className="island-status">
                  <PhaseIcon phase={phase} />
                  <span>{phaseLabel(snap)}</span>
                </span>
              </span>
            </button>
            <span
              className={`island-mic-pill ${micOn ? "on" : "off"}`}
              title={micOn ? "The microphone is active" : "The microphone is off"}
              aria-label={micOn ? "Microphone active" : "Microphone off"}
            >
              <Mic className="island-ico" />
              <span>{micOn ? "Mic live" : "Mic off"}</span>
            </span>
            <div className="island-head-actions">
              {snap.observing && (
                <span className="island-chip observe" title="Screen observation is on: Sollstice looks at the screen when it changes during continuous mode" aria-label="Observing the screen">
                  <ScanEye className="island-ico" />
                  Observing
                </span>
              )}
              {snap.observationPaused && (
                <span className="island-chip paused" title="Screen observation is paused until you resume it or continuous mode ends" aria-label="Screen observation paused">
                  <EyeOff className="island-ico" />
                  Watch paused
                </span>
              )}
              {snap.control && (
                <span className="island-chip control" title={`Sollstice is controlling the ${snap.control}`} aria-label={`Controlling the ${snap.control}`}>
                  <MousePointerClick className="island-ico" />
                  {snap.control}
                </span>
              )}
              {snap.continuous && (
                <span className="island-chip cont" title="Continuous conversation is on">
                  <Radio className="island-ico" />
                  Continuous
                </span>
              )}
              {snap.voiceOnly && (
                <span className="island-chip" title="Voice-only conversation mode">
                  Voice only
                </span>
              )}
              <button
                type="button"
                className={`island-icon-btn ${historyOpen ? "active" : ""}`}
                onClick={toggleHistory}
                title={historyOpen ? "Hide conversation history" : "Show conversation history"}
                aria-label="Toggle conversation history"
                aria-pressed={historyOpen}
              >
                <History className="island-ico" />
              </button>
              <button
                type="button"
                className="island-icon-btn"
                onClick={() => act("open-main")}
                title="Open the full Sollstice window"
                aria-label="Open the full Sollstice window"
              >
                <AppWindow className="island-ico" />
              </button>
              <button
                type="button"
                className="island-icon-btn"
                onClick={collapse}
                title="Collapse the island"
                aria-label="Collapse the island"
              >
                <ChevronUp className="island-ico" />
              </button>
            </div>
          </header>

          <div className="island-body">
            {/* Microphone / live transcription */}
            {isListeningPhase && (
              <section className={`island-live ${snap.finalizing ? "finalizing" : ""}`} aria-live="polite">
                <div className="island-live-head">
                  <span className="island-live-badge">
                    <span className="island-pulse" aria-hidden="true" />
                    <Mic className="island-ico" />
                    {snap.finalizing ? "Transcribing" : "Listening"}
                  </span>
                  {!snap.finalizing && <Equalizer bars={12} />}
                </div>
                {snap.partial ? (
                  <p className="island-partial">
                    {snap.partial}
                    {!snap.finalizing && <span className="island-caret" aria-hidden="true" />}
                  </p>
                ) : (
                  <p className="island-live-hint">{listeningHint(snap)}</p>
                )}
                {snap.partial && !snap.finalizing && <p className="island-live-hint">{listeningHint(snap)}</p>}
              </section>
            )}

            {/* Task progress */}
            {snap.task && !isListeningPhase && (
              <section className={`island-task status-${snap.task.status}`} aria-live="polite">
                <span className="island-task-icon" aria-hidden="true">
                  {snap.task.status === "running" ? (
                    <Loader2 className="island-ico island-spin" />
                  ) : snap.task.status === "done" ? (
                    <Check className="island-ico" />
                  ) : (
                    <AlertTriangle className="island-ico" />
                  )}
                </span>
                <div className="island-task-text">
                  <span className="island-task-label">
                    {snap.task.status === "running" ? "Task in progress" : snap.task.status === "denied" ? "Action denied" : `Task ${snap.task.status}`}
                    <code>{snap.task.name}</code>
                  </span>
                  {snap.task.summary && <p>{snap.task.summary}</p>}
                </div>
              </section>
            )}

            {/* Multi-step task plan */}
            {snap.plan && snap.plan.steps.length > 0 && !isListeningPhase && (
              <section className={`island-plan status-${snap.plan.status}`} aria-label="Task plan">
                <div className="island-plan-head">
                  <span className="island-plan-goal">{snap.plan.goal}</span>
                  <span className="island-plan-count">
                    {snap.plan.done}/{snap.plan.total}
                  </span>
                </div>
                <div className="island-plan-bar" aria-hidden="true">
                  <i
                    style={{
                      width: `${snap.plan.total ? Math.round(((snap.plan.done + snap.plan.skipped) / snap.plan.total) * 100) : 0}%`,
                    }}
                  />
                </div>
                <ol className="island-plan-steps">
                  {snap.plan.steps.map((step, i) => (
                    <li key={i} className={`step-${step.status}`}>
                      <span className="island-plan-mark" aria-hidden="true">
                        {step.status === "done" ? (
                          <Check className="island-ico" />
                        ) : step.status === "in_progress" ? (
                          <Loader2 className="island-ico island-spin" />
                        ) : step.status === "failed" ? (
                          <AlertTriangle className="island-ico" />
                        ) : step.status === "skipped" ? (
                          <Minus className="island-ico" />
                        ) : (
                          <span className="island-plan-dot" />
                        )}
                      </span>
                      <span className="island-plan-step-title">{step.title}</span>
                    </li>
                  ))}
                </ol>
              </section>
            )}

            {/* Error */}
            {phase === "error" && (
              <section className="island-error" role="alert">
                <AlertTriangle className="island-ico island-error-ico" />
                <div className="island-error-body">
                  <p>{snap.error ?? "Something went wrong. Open Sollstice for details."}</p>
                  <div className="island-error-actions">
                    <button type="button" className="island-btn primary" onClick={() => act("open-main")}>
                      Open Sollstice
                    </button>
                    <button type="button" className="island-btn" onClick={() => act("dismiss-error")}>
                      Dismiss
                    </button>
                  </div>
                </div>
                <button type="button" className="island-icon-btn" onClick={() => act("dismiss-error")} aria-label="Dismiss error">
                  <X className="island-ico" />
                </button>
              </section>
            )}

            {/* Calm notice (for example no speech recognised) */}
            {phase !== "error" && snap.notice && (
              <section className="island-notice" role="status">
                <Info className="island-ico" />
                <p>{snap.notice}</p>
                <button type="button" className="island-icon-btn" onClick={() => act("dismiss-error")} aria-label="Dismiss notice">
                  <X className="island-ico" />
                </button>
              </section>
            )}

            {/* Response */}
            {showResponse && (
              <section className="island-response" aria-live="polite">
                <div className="island-section-head">
                  <span className="island-who">
                    Sollstice
                    {snap.responseStreaming && <span className="island-writing">writing…</span>}
                  </span>
                  {snap.speaking && (
                    <span className="island-speaking-tag">
                      <Equalizer bars={14} />
                      Speaking
                    </span>
                  )}
                </div>
                {snap.command && phase !== "speaking" && (
                  <p className="island-command" title={snap.command}>
                    <span>You</span>
                    {snap.command}
                  </p>
                )}
                <p ref={responseRef} className={`island-response-text ${snap.responseStreaming ? "streaming" : ""}`}>
                  {snap.response}
                  {snap.responseStreaming && <span className="island-caret" aria-hidden="true" />}
                </p>
              </section>
            )}

            {/* Thinking with no text yet */}
            {phase === "thinking" && !showResponse && (
              <section className="island-thinking" aria-live="polite">
                <span className="island-thinking-dots" aria-hidden="true">
                  <i />
                  <i />
                  <i />
                </span>
                <p>{snap.command ? "Thinking about your request…" : "Thinking…"}</p>
                {snap.command && (
                  <p className="island-command" title={snap.command}>
                    <span>You</span>
                    {snap.command}
                  </p>
                )}
              </section>
            )}

            {/* Idle with continuous on */}
            {phase === "idle" && snap.continuous && (
              <section className="island-idle-note" aria-live="polite">
                <Radio className="island-ico" />
                <p>
                  Continuous conversation is on.{" "}
                  {snap.ttsEnabled ? "Sollstice listens, answers out loud and listens again." : "Spoken replies are off, so answers stay on the island."}
                  {snap.observing
                    ? " Screen observation is on: Sollstice looks when the screen changes."
                    : snap.observationPaused
                      ? " Screen observation is paused."
                      : ""}
                </p>
              </section>
            )}

            {/* Speaking without a visible response (for example a resumed reply) */}
            {phase === "speaking" && !showResponse && (
              <section className="island-speaking" aria-live="polite">
                <Equalizer bars={18} />
                <p>Speaking the reply…</p>
              </section>
            )}

            {/* Context strip */}
            <button
              type="button"
              className="island-context"
              onClick={toggleHistory}
              aria-expanded={historyOpen}
              title="Show or hide the conversation history"
            >
              <History className="island-ico" />
              <span className="island-context-title">{snap.conversationTitle}</span>
              <span className="island-context-meta">
                {snap.history.length === 0 ? "No messages yet" : `${snap.history.length} ${snap.history.length === 1 ? "message" : "messages"}`}
              </span>
              {historyOpen ? <ChevronUp className="island-ico" /> : <ChevronDown className="island-ico" />}
            </button>

            {/* Expandable history */}
            {historyOpen && (
              <section className="island-history" aria-label="Conversation history">
                {snap.history.length === 0 ? (
                  <p className="island-empty">
                    No conversation yet. Hold {holdLabel} and speak, or tap the microphone to start.
                  </p>
                ) : (
                  <ol className="island-history-list">
                    {snap.history.map((item) => (
                      <li key={item.id} className={`island-history-item ${item.role}`}>
                        <span className="island-history-who">{item.role === "user" ? "You" : "Sollstice"}</span>
                        <p>{item.text}</p>
                      </li>
                    ))}
                  </ol>
                )}
              </section>
            )}

            {/* Controls */}
            <footer className="island-controls">
              <div className="island-controls-main">
                {isListeningPhase && mode !== "hold" && (
                  <button
                    type="button"
                    className="island-btn primary"
                    onClick={() => (mode === "continuous" ? act("continuous-toggle") : act("microphone"))}
                    title={mode === "continuous" ? "End continuous conversation" : "Finish and send now"}
                  >
                    {mode === "continuous" ? <Square className="island-ico" /> : <Mic className="island-ico" />}
                    {mode === "continuous" ? "End conversation" : "Send now"}
                  </button>
                )}
                {isListeningPhase && mode === "hold" && (
                  <span className="island-hint">Release {holdLabel} to send.</span>
                )}
                {snap.speaking && (
                  <button type="button" className="island-btn primary" onClick={() => act("interrupt")} title="Stop speaking at once">
                    <VolumeX className="island-ico" />
                    Interrupt
                  </button>
                )}
                {snap.canStopTask && (
                  <button type="button" className="island-btn" onClick={() => act("stop-task")} title="Stop the current reply or task">
                    <Square className="island-ico" />
                    Stop task
                  </button>
                )}
                {(snap.observing || snap.observationPaused) && (
                  <button
                    type="button"
                    className="island-btn"
                    onClick={() => act("observation-toggle")}
                    title={
                      snap.observationPaused
                        ? "Resume automatic screen observation"
                        : "Pause automatic screen observation until you resume it or continuous mode ends"
                    }
                  >
                    {snap.observationPaused ? <ScanEye className="island-ico" /> : <EyeOff className="island-ico" />}
                    {snap.observationPaused ? "Resume watch" : "Pause watch"}
                  </button>
                )}
                {!isListeningPhase && !snap.speaking && !snap.canStopTask && phase !== "error" && (
                  <>
                    {snap.continuous ? (
                      <button type="button" className="island-btn" onClick={() => act("continuous-toggle")} title="End continuous conversation">
                        <Square className="island-ico" />
                        End conversation
                      </button>
                    ) : (
                      <>
                        <button
                          type="button"
                          className="island-btn primary"
                          onClick={() => act("microphone")}
                          disabled={settings ? !settings.voice.dictation_enabled : false}
                          title={
                            settings && !settings.voice.dictation_enabled
                              ? "Dictation is turned off in Voice settings"
                              : "Start hands-free dictation. Pause or press again to send."
                          }
                        >
                          <Mic className="island-ico" />
                          Talk
                        </button>
                        <button type="button" className="island-btn" onClick={() => act("continuous-toggle")} title="Start a hands-free voice conversation">
                          <Radio className="island-ico" />
                          Continuous
                        </button>
                      </>
                    )}
                  </>
                )}
                {phase === "error" && (
                  <button type="button" className="island-btn primary" onClick={() => act("open-main")}>
                    <AppWindow className="island-ico" />
                    Fix in Sollstice
                  </button>
                )}
              </div>
              <span className="island-shortcuts" title="Global shortcuts">
                {holdLabel} hold · {continuousLabel} continuous
              </span>
            </footer>
          </div>
        </div>
      </div>
    </div>
  );
}
