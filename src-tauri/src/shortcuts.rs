//! System-wide keyboard shortcuts.
//!
//! All shortcuts are handled by one Windows low-level keyboard hook
//! (`WH_KEYBOARD_LL`). A hook is used instead of `RegisterHotKey` because two
//! of the required defaults are modifier-only chords (hold Ctrl+Alt to talk,
//! tap Ctrl+Win to toggle continuous conversation) and because hold-to-talk
//! needs both the key-down and key-up events.
//!
//! Design rules:
//! - The hook never blocks: it updates a small state machine and sends
//!   signals through a channel to a dispatcher thread.
//! - Chord keys are consumed so the focused app does not also act on them.
//!   Modifier keys in a modifier-only chord are never consumed.
//! - Hold-to-talk arms for 160 ms. If a third key arrives in that window the
//!   hold is cancelled and the full chord is handled instead (for example
//!   Ctrl+Alt+Space opens the island instead of starting a recording).
//! - A 20 ms watchdog re-checks modifier state with `GetAsyncKeyState`, so a
//!   missed key-up (for example while Windows switches desktops) cannot leave
//!   a hold or continuous chord stuck.

use crate::settings::ShortcutSettings;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};

pub const HOLD_ARM_MS: u64 = 160;
pub const TEST_TIMEOUT_MS: u64 = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    HoldToTalk,
    ContinuousConversation,
    OpenIsland,
    Interrupt,
    ToggleMic,
    StopTask,
    OpenHistory,
}

pub const ACTIONS: [Action; 7] = [
    Action::HoldToTalk,
    Action::ContinuousConversation,
    Action::OpenIsland,
    Action::Interrupt,
    Action::ToggleMic,
    Action::StopTask,
    Action::OpenHistory,
];

impl Action {
    pub fn id(self) -> &'static str {
        match self {
            Action::HoldToTalk => "hold_to_talk",
            Action::ContinuousConversation => "continuous_conversation",
            Action::OpenIsland => "open_island",
            Action::Interrupt => "interrupt",
            Action::ToggleMic => "toggle_mic",
            Action::StopTask => "stop_task",
            Action::OpenHistory => "open_history",
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        ACTIONS.iter().copied().find(|a| a.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::HoldToTalk => "Hold to talk",
            Action::ContinuousConversation => "Continuous conversation",
            Action::OpenIsland => "Open or expand Sollstice",
            Action::Interrupt => "Interrupt speech or reply",
            Action::ToggleMic => "Toggle microphone",
            Action::StopTask => "Stop current task",
            Action::OpenHistory => "Open conversation history",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Action::HoldToTalk => "Hold both keys, speak, then release either key to send.",
            Action::ContinuousConversation => {
                "Tap once to start a hands-free voice conversation. Tap again to stop."
            }
            Action::OpenIsland => "Expands the floating island, or collapses it when already open.",
            Action::Interrupt => {
                "Stops Sollstice's speech immediately and cancels the reply in progress."
            }
            Action::ToggleMic => "Starts or stops dictation without touching the mouse.",
            Action::StopTask => "Cancels the running reply or desktop task and stops speech.",
            Action::OpenHistory => "Opens the island with the conversation history panel.",
        }
    }

    pub fn allows_modifier_only(self) -> bool {
        matches!(self, Action::HoldToTalk | Action::ContinuousConversation)
    }

    pub fn accelerator(self, settings: &ShortcutSettings) -> &str {
        match self {
            Action::HoldToTalk => &settings.hold_to_talk,
            Action::ContinuousConversation => &settings.continuous_conversation,
            Action::OpenIsland => &settings.open_island,
            Action::Interrupt => &settings.interrupt,
            Action::ToggleMic => &settings.toggle_mic,
            Action::StopTask => &settings.stop_task,
            Action::OpenHistory => &settings.open_history,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Mods {
    pub fn contains(self, required: Mods) -> bool {
        (!required.ctrl || self.ctrl)
            && (!required.alt || self.alt)
            && (!required.shift || self.shift)
            && (!required.win || self.win)
    }

    pub fn any(self) -> bool {
        self.ctrl || self.alt || self.shift || self.win
    }

    pub fn count(self) -> u8 {
        self.ctrl as u8 + self.alt as u8 + self.shift as u8 + self.win as u8
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedShortcut {
    pub mods: Mods,
    pub key: Option<u16>,
    pub display: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ShortcutStatus {
    pub id: String,
    pub label: String,
    pub description: String,
    pub accelerator: String,
    /// False when the user removed the shortcut.
    pub active: bool,
    /// True when the hook is running and the shortcut is valid and active.
    pub registered: bool,
    pub modifier_only: bool,
    pub error: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShortcutReport {
    pub hook_active: bool,
    pub platform: String,
    pub hold_arm_ms: u64,
    pub shortcuts: Vec<ShortcutStatus>,
}

pub fn key_name(vk: u16) -> Option<&'static str> {
    Some(match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x1B => "Esc",
        0x20 => "Space",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2D => "Insert",
        0x2E => "Delete",
        0x30..=0x39 => ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]
            .get((vk - 0x30) as usize)
            .copied()
            .unwrap_or("0"),
        0x41..=0x5A => [
            "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q",
            "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
        ]
        .get((vk - 0x41) as usize)
        .copied()
        .unwrap_or("A"),
        0x70 => "F1",
        0x71 => "F2",
        0x72 => "F3",
        0x73 => "F4",
        0x74 => "F5",
        0x75 => "F6",
        0x76 => "F7",
        0x77 => "F8",
        0x78 => "F9",
        0x79 => "F10",
        0x7A => "F11",
        0x7B => "F12",
        0x7C => "F13",
        0x7D => "F14",
        0x7E => "F15",
        0x7F => "F16",
        0x80 => "F17",
        0x81 => "F18",
        0x82 => "F19",
        0x83 => "F20",
        0x84 => "F21",
        0x85 => "F22",
        0x86 => "F23",
        0x87 => "F24",
        _ => return None,
    })
}

pub fn key_code(token: &str) -> Option<u16> {
    let up = token.trim().to_uppercase();
    let fixed = match up.as_str() {
        "BACKSPACE" => 0x08,
        "TAB" => 0x09,
        "ENTER" | "RETURN" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "SPACE" | "SPACEBAR" => 0x20,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "END" => 0x23,
        "HOME" => 0x24,
        "LEFT" | "LEFTARROW" => 0x25,
        "UP" | "UPARROW" => 0x26,
        "RIGHT" | "RIGHTARROW" => 0x27,
        "DOWN" | "DOWNARROW" => 0x28,
        "INSERT" | "INS" => 0x2D,
        "DELETE" | "DEL" => 0x2E,
        _ => {
            let chars: Vec<char> = up.chars().collect();
            if chars.len() == 1 && chars[0].is_ascii_alphanumeric() {
                return Some(chars[0] as u16);
            }
            if let Some(rest) = up.strip_prefix('F') {
                if let Ok(n) = rest.parse::<u16>() {
                    if (1..=24).contains(&n) {
                        return Some(0x70 + (n - 1));
                    }
                }
            }
            return None;
        }
    };
    Some(fixed)
}

/// Parse a shortcut string such as `Ctrl+Alt+Shift+M` or `Ctrl+Alt`.
pub fn parse_shortcut(raw: &str) -> Result<ParsedShortcut, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("The shortcut is empty.".into());
    }
    let mut mods = Mods::default();
    let mut key: Option<u16> = None;
    for part in text.split('+') {
        let token = part.trim();
        if token.is_empty() {
            return Err(format!("`{raw}` is not a valid shortcut."));
        }
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods.ctrl = true,
            "alt" | "option" => mods.alt = true,
            "shift" => mods.shift = true,
            "win" | "windows" | "super" | "meta" | "cmd" | "command" => mods.win = true,
            _ => {
                let code = key_code(token).ok_or_else(|| {
                    format!("`{token}` is not a key Sollstice can use in a shortcut.")
                })?;
                if key.is_some() {
                    return Err(format!(
                        "`{raw}` has more than one key. Use modifiers plus one key, or modifiers only for hold/toggle."
                    ));
                }
                key = Some(code);
            }
        }
    }
    if !mods.any() {
        return Err(format!("`{raw}` needs at least one modifier key."));
    }
    if !mods.ctrl {
        return Err(format!(
            "`{raw}` must include Ctrl. Every Sollstice shortcut starts with Ctrl so it does not take ordinary keys."
        ));
    }
    let mut pieces: Vec<&str> = Vec::new();
    if mods.ctrl {
        pieces.push("Ctrl");
    }
    if mods.alt {
        pieces.push("Alt");
    }
    if mods.shift {
        pieces.push("Shift");
    }
    if mods.win {
        pieces.push("Win");
    }
    if let Some(code) = key {
        pieces.push(key_name(code).unwrap_or("Key"));
    }
    Ok(ParsedShortcut {
        mods,
        key,
        display: pieces.join("+"),
    })
}

/// Windows and widely used application shortcuts that Sollstice should warn about.
fn known_conflicts(parsed: &ParsedShortcut) -> Vec<String> {
    let mut out = Vec::new();
    let d = parsed.display.as_str();
    match d {
        "Ctrl+Alt+Delete" | "Ctrl+Alt+Del" => out.push(
            "Windows reserves Ctrl+Alt+Delete for the secure attention screen. Sollstice cannot intercept it.".into(),
        ),
        "Ctrl+Shift+Esc" => {
            out.push("Windows uses Ctrl+Shift+Esc to open Task Manager.".into());
        }
        "Ctrl+Alt+Tab" => {
            out.push("Windows uses Ctrl+Alt+Tab to keep the task switcher open.".into());
        }
        "Ctrl+Alt+Space" => out.push(
            "Visual Studio uses Ctrl+Alt+Space in text editors (toggle completion mode). Sollstice takes priority while it runs.".into(),
        ),
        "Ctrl+Alt+M" => out.push(
            "Microsoft Word, PowerPoint and Outlook use Ctrl+Alt+M to insert a comment. Choose another shortcut if you use Office.".into(),
        ),
        "Ctrl+Alt+S" => out.push(
            "Microsoft Word (split window), OneNote (stop playback) and Edge DevTools (save all) use Ctrl+Alt+S.".into(),
        ),
        "Ctrl+Alt+Left" | "Ctrl+Alt+Right" => {
            out.push("Graphics drivers and Linux desktops often use Ctrl+Alt+arrow keys to rotate or switch desktops.".into());
        }
        _ => {}
    }
    if parsed.key.is_none()
        && parsed.mods.ctrl
        && parsed.mods.alt
        && !parsed.mods.shift
        && !parsed.mods.win
    {
        out.push(
            "On some keyboard layouts Ctrl+Alt acts as AltGr. If you type AltGr characters, pick another hold shortcut.".into(),
        );
    }
    if parsed.key.is_none() && parsed.mods.ctrl && parsed.mods.win {
        out.push(
            "Ctrl+Win plus an arrow key switches Windows virtual desktops. Sollstice only toggles when you press and release Ctrl+Win alone.".into(),
        );
    }
    out
}

/// Validate one shortcut against the others. Returns the parsed chord when valid.
pub fn validate_shortcut(
    action: Action,
    raw: &str,
    settings: &ShortcutSettings,
) -> (Option<ParsedShortcut>, Option<String>, Vec<String>) {
    let text = raw.trim();
    if text.is_empty() {
        return (None, None, Vec::new());
    }
    let parsed = match parse_shortcut(text) {
        Ok(p) => p,
        Err(e) => return (None, Some(e), Vec::new()),
    };
    if parsed.key.is_none() {
        if !action.allows_modifier_only() {
            return (
                None,
                Some(format!(
                    "`{}` needs one letter, number or function key as well as modifiers.",
                    parsed.display
                )),
                Vec::new(),
            );
        }
        if parsed.mods.count() < 2 {
            return (
                None,
                Some(format!(
                    "`{}` needs at least two modifiers (for example Ctrl+Alt) so normal Ctrl shortcuts still work.",
                    parsed.display
                )),
                Vec::new(),
            );
        }
    }
    let mut blocking: Option<String> = None;
    for other in ACTIONS {
        if other == action {
            continue;
        }
        let other_raw = other.accelerator(settings).trim();
        if other_raw.is_empty() {
            continue;
        }
        if let Ok(other_parsed) = parse_shortcut(other_raw) {
            if other_parsed.mods == parsed.mods && other_parsed.key == parsed.key {
                blocking = Some(format!(
                    "Also used by \"{}\". Give each action its own shortcut.",
                    other.label()
                ));
                break;
            }
        }
    }
    let warnings = known_conflicts(&parsed);
    if blocking.is_none() {
        if let Some(reserved) = warnings.iter().find(|w| w.starts_with("Windows reserves")) {
            blocking = Some(reserved.clone());
        }
    }
    if blocking.is_some() {
        (None, blocking, warnings)
    } else {
        (Some(parsed), None, warnings)
    }
}

// ---------------------------------------------------------------------------
// Pure key-state machine (unit-tested)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    HoldStart,
    HoldEnd,
    HoldCancel,
    ToggleContinuous,
    OpenIsland,
    Interrupt,
    ToggleMic,
    StopTask,
    OpenHistory,
    TestResult { action: String, ok: bool },
}

#[derive(Debug, Clone)]
struct ActiveShortcut {
    action: Action,
    parsed: ParsedShortcut,
}

#[derive(Debug, Clone)]
enum HoldState {
    Armed {
        deadline_ms: u64,
        shortcut: ActiveShortcut,
    },
    Active {
        shortcut: ActiveShortcut,
    },
}

#[derive(Debug, Clone)]
struct ChordPending {
    shortcut: ActiveShortcut,
    dirty: bool,
}

#[derive(Debug, Clone)]
struct TestState {
    action: Action,
    parsed: ParsedShortcut,
    deadline_ms: u64,
}

#[derive(Debug, Default)]
pub struct Engine {
    active: Vec<ActiveShortcut>,
    allow_injected: bool,
    down: std::collections::HashSet<u16>,
    hold: Option<HoldState>,
    chord: Option<ChordPending>,
    suppress: std::collections::HashSet<u16>,
    test: Option<TestState>,
    /// True while the settings UI records a new shortcut: keys pass through to
    /// the focused window and no Sollstice action (including hold-to-talk) fires.
    suspended: bool,
}

fn is_modifier_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5
    )
}

fn mods_from_down(down: &std::collections::HashSet<u16>) -> Mods {
    Mods {
        ctrl: down.contains(&0xA2) || down.contains(&0xA3) || down.contains(&0x11),
        alt: down.contains(&0xA4) || down.contains(&0xA5) || down.contains(&0x12),
        shift: down.contains(&0xA0) || down.contains(&0xA1) || down.contains(&0x10),
        win: down.contains(&0x5B) || down.contains(&0x5C),
    }
}

/// Signals emitted when a pending tap chord completes cleanly (only
/// Ctrl+Win taps create a pending chord).
fn chord_signal(action: Action) -> Option<Signal> {
    Some(match action {
        Action::ContinuousConversation => Signal::ToggleContinuous,
        other => return signal_for(other),
    })
}

fn signal_for(action: Action) -> Option<Signal> {
    Some(match action {
        Action::HoldToTalk => return None,
        Action::ContinuousConversation => return None,
        Action::OpenIsland => Signal::OpenIsland,
        Action::Interrupt => Signal::Interrupt,
        Action::ToggleMic => Signal::ToggleMic,
        Action::StopTask => Signal::StopTask,
        Action::OpenHistory => Signal::OpenHistory,
    })
}

impl Engine {
    pub fn set_config(&mut self, settings: &ShortcutSettings, allow_injected: bool) {
        self.active.clear();
        for action in ACTIONS {
            let raw = action.accelerator(settings);
            let (parsed, error, _) = validate_shortcut(action, raw, settings);
            if error.is_none() {
                if let Some(parsed) = parsed {
                    self.active.push(ActiveShortcut { action, parsed });
                }
            }
        }
        self.allow_injected = allow_injected;
        self.hold = None;
        self.chord = None;
        self.suppress.clear();
        self.test = None;
    }

    fn hold_shortcut(&self) -> Option<ActiveShortcut> {
        self.active
            .iter()
            .find(|s| s.action == Action::HoldToTalk && s.parsed.key.is_none())
            .cloned()
    }

    pub fn begin_test(&mut self, action: Action, parsed: ParsedShortcut, now_ms: u64) {
        self.test = Some(TestState {
            action,
            parsed,
            deadline_ms: now_ms + TEST_TIMEOUT_MS,
        });
    }

    fn check_test_on_chord(&mut self, mods: Mods, key: Option<u16>, out: &mut Vec<Signal>) -> bool {
        let matched = match &self.test {
            Some(t) => t.parsed.mods == mods && t.parsed.key == key,
            None => false,
        };
        if matched {
            if let Some(t) = self.test.take() {
                out.push(Signal::TestResult {
                    action: t.action.id().to_string(),
                    ok: true,
                });
            }
        }
        matched
    }

    /// Process a single key transition. Returns the signals to dispatch and
    /// whether the hook should consume the key.
    pub fn handle_key(&mut self, vk: u16, down: bool, now_ms: u64) -> (Vec<Signal>, bool) {
        let mut out = Vec::new();
        if self.suspended && self.test.is_none() {
            return (out, false);
        }
        let modifier = is_modifier_vk(vk);

        if down {
            let repeat = self.down.contains(&vk);
            self.down.insert(vk);
            if repeat {
                let consume = !modifier && self.suppress.contains(&vk);
                return (out, consume);
            }
            let mods = mods_from_down(&self.down);

            if modifier {
                // A running test of a modifier-only chord succeeds as soon as
                // the exact chord is held.
                if let Some(t) = self.test.clone() {
                    if t.parsed.key.is_none() && t.parsed.mods == mods {
                        self.test = None;
                        out.push(Signal::TestResult {
                            action: t.action.id().to_string(),
                            ok: true,
                        });
                        return (out, false);
                    }
                }
                // An armed hold is cancelled if an extra modifier is added
                // before it activated (for example Ctrl+Alt+Shift+M).
                if let Some(HoldState::Armed { shortcut, .. }) = &self.hold {
                    if mods != shortcut.parsed.mods {
                        self.hold = None;
                    }
                }
                // An extra modifier during a pending Ctrl+Win tap turns it into
                // a longer chord and must not toggle continuous conversation.
                if let Some(chord) = &mut self.chord {
                    if mods != chord.shortcut.parsed.mods {
                        chord.dirty = true;
                    }
                }
                if self.hold.is_none() && self.chord.is_none() {
                    if let Some(shortcut) = self.hold_shortcut() {
                        if shortcut.parsed.mods == mods {
                            self.hold = Some(HoldState::Armed {
                                deadline_ms: now_ms + HOLD_ARM_MS,
                                shortcut,
                            });
                            return (out, false);
                        }
                    }
                    if let Some(shortcut) = self
                        .active
                        .iter()
                        .find(|s| {
                            s.action == Action::ContinuousConversation && s.parsed.key.is_none()
                        })
                        .cloned()
                    {
                        if shortcut.parsed.mods == mods {
                            self.chord = Some(ChordPending {
                                shortcut,
                                dirty: false,
                            });
                        }
                    }
                }
                return (out, false);
            }

            // Non-modifier key.
            let repeat_consumed = self.suppress.contains(&vk);
            if repeat_consumed {
                return (out, true);
            }
            // A real key press while a modifier-only chord is down means the
            // user is typing a longer chord: cancel the hold (stop listening
            // without sending) and mark the tap chord as dirty.
            if let Some(hold) = self.hold.take() {
                if matches!(hold, HoldState::Active { .. }) {
                    out.push(Signal::HoldCancel);
                }
            }
            if let Some(chord) = &mut self.chord {
                chord.dirty = true;
            }

            // Test mode takes priority over running the action.
            if self.check_test_on_chord(mods, Some(vk), &mut out) {
                self.suppress.insert(vk);
                return (out, true);
            }

            if let Some(shortcut) = self
                .active
                .iter()
                .find(|s| s.parsed.key == Some(vk) && s.parsed.mods == mods)
                .cloned()
            {
                if let Some(sig) = signal_for(shortcut.action) {
                    self.suppress.insert(vk);
                    out.push(sig);
                    return (out, true);
                }
            }
            return (out, false);
        }

        // Key up.
        let was_down = self.down.remove(&vk);
        if !was_down {
            return (out, false);
        }
        if modifier {
            let mods = mods_from_down(&self.down);
            match &self.hold {
                Some(HoldState::Armed { shortcut, .. }) => {
                    if !mods.contains(shortcut.parsed.mods) {
                        self.hold = None;
                    }
                }
                Some(HoldState::Active { shortcut }) if !mods.contains(shortcut.parsed.mods) => {
                    self.hold = None;
                    out.push(Signal::HoldEnd);
                }
                Some(HoldState::Active { .. }) => {}
                None => {}
            }
            if let Some(chord) = &self.chord {
                if !mods.contains(chord.shortcut.parsed.mods) {
                    let chord = self.chord.take().unwrap_or(ChordPending {
                        shortcut: ActiveShortcut {
                            action: Action::ContinuousConversation,
                            parsed: ParsedShortcut {
                                mods: Mods::default(),
                                key: None,
                                display: String::new(),
                            },
                        },
                        dirty: true,
                    });
                    if !chord.dirty {
                        if let Some(sig) = chord_signal(chord.shortcut.action) {
                            out.push(sig);
                        }
                    }
                }
            }
            return (out, false);
        }
        let consume = self.suppress.remove(&vk);
        (out, consume)
    }

    /// Watchdog tick. `down` reports whether a virtual key is currently held
    /// in Windows. Stale entries (missed key-up events) are pruned first so a
    /// shortcut can never stay stuck or need a second press to recover.
    pub fn tick(&mut self, now_ms: u64, down: impl Fn(i32) -> bool) -> Vec<Signal> {
        let mut out = Vec::new();
        if self.suspended && self.test.is_none() {
            self.hold = None;
            self.chord = None;
            self.suppress.clear();
            return out;
        }
        self.down.retain(|vk| down(*vk as i32));
        // A consumed chord key whose key-up was missed must not swallow the
        // next physical press of that key.
        self.suppress.retain(|vk| down(*vk as i32));
        let mods_down = |m: Mods| -> bool {
            (!m.ctrl || down(0xA2i32) || down(0xA3i32))
                && (!m.alt || down(0xA4i32) || down(0xA5i32))
                && (!m.shift || down(0xA0i32) || down(0xA1i32))
                && (!m.win || down(0x5Bi32) || down(0x5Ci32))
        };
        match self.hold.clone() {
            Some(HoldState::Armed {
                deadline_ms,
                shortcut,
            }) => {
                let exact = mods_from_down(&self.down) == shortcut.parsed.mods;
                if !exact || !mods_down(shortcut.parsed.mods) {
                    self.hold = None;
                    out.push(Signal::HoldCancel);
                } else if now_ms >= deadline_ms {
                    self.hold = Some(HoldState::Active { shortcut });
                    out.push(Signal::HoldStart);
                }
            }
            Some(HoldState::Active { shortcut }) if !mods_down(shortcut.parsed.mods) => {
                self.hold = None;
                out.push(Signal::HoldEnd);
            }
            Some(HoldState::Active { .. }) => {}
            None => {}
        }
        if let Some(chord) = self.chord.clone() {
            if !mods_down(chord.shortcut.parsed.mods) {
                self.chord = None;
                if !chord.dirty {
                    if let Some(sig) = chord_signal(chord.shortcut.action) {
                        out.push(sig);
                    }
                }
            }
        }
        if let Some(t) = &self.test {
            if now_ms >= t.deadline_ms {
                let action = self.test.take().map(|t| t.action.id().to_string());
                if let Some(action) = action {
                    out.push(Signal::TestResult { action, ok: false });
                }
            }
        }
        out
    }

    /// Reset transient key state when the desktop is locked or focus changes.
    pub fn release_all(&mut self) -> Vec<Signal> {
        let mut out = Vec::new();
        if matches!(self.hold, Some(HoldState::Active { .. })) {
            out.push(Signal::HoldCancel);
        }
        self.hold = None;
        self.chord = None;
        self.suppress.clear();
        self.down.clear();
        self.suspended = false;
        out
    }
}

// ---------------------------------------------------------------------------
// Status helpers
// ---------------------------------------------------------------------------

pub fn build_report(settings: &ShortcutSettings, hook_active: bool) -> ShortcutReport {
    let mut shortcuts = Vec::new();
    for action in ACTIONS {
        let raw = action.accelerator(settings).trim().to_string();
        let active = !raw.is_empty();
        let (parsed, error, warnings) = validate_shortcut(action, &raw, settings);
        let modifier_only = parsed.as_ref().map(|p| p.key.is_none()).unwrap_or(false);
        let registered = hook_active && active && error.is_none();
        shortcuts.push(ShortcutStatus {
            id: action.id().to_string(),
            label: action.label().to_string(),
            description: action.description().to_string(),
            accelerator: parsed
                .as_ref()
                .map(|p| p.display.clone())
                .unwrap_or(raw.clone()),
            active,
            registered,
            modifier_only,
            error,
            warnings,
        });
    }
    ShortcutReport {
        hook_active,
        platform: std::env::consts::OS.to_string(),
        hold_arm_ms: HOLD_ARM_MS,
        shortcuts,
    }
}

#[derive(Debug, Serialize)]
pub struct TestStart {
    pub action: String,
    pub accelerator: String,
    pub timeout_ms: u64,
}

// ---------------------------------------------------------------------------
// Global state, dispatcher and Windows hook
// ---------------------------------------------------------------------------

static ENGINE: OnceLock<Mutex<Engine>> = OnceLock::new();
static SIGNAL_TX: OnceLock<mpsc::Sender<Signal>> = OnceLock::new();
static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);

fn engine() -> &'static Mutex<Engine> {
    ENGINE.get_or_init(|| Mutex::new(Engine::default()))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn action_for_signal(signal: &Signal) -> Option<&'static str> {
    Some(match signal {
        Signal::HoldStart => "hold-start",
        Signal::HoldEnd => "hold-end",
        Signal::HoldCancel => "hold-cancel",
        Signal::ToggleContinuous => "continuous-toggle",
        Signal::OpenIsland => "open-island",
        Signal::Interrupt => "interrupt",
        Signal::ToggleMic => "toggle-mic",
        Signal::StopTask => "stop-task",
        Signal::OpenHistory => "open-history",
        Signal::TestResult { .. } => return None,
    })
}

fn dispatch_signals(signals: Vec<Signal>) {
    if signals.is_empty() {
        return;
    }
    if let Some(tx) = SIGNAL_TX.get() {
        for s in signals {
            let _ = tx.send(s);
        }
    }
}

fn hooks_supported() -> bool {
    cfg!(windows)
}

fn allow_injected_from_env() -> bool {
    std::env::var("SOLLSTICE_ALLOW_INJECTED_KEYS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

#[cfg(windows)]
fn spawn_dispatcher(app: tauri::AppHandle, rx: mpsc::Receiver<Signal>) {
    use tauri::Emitter;
    std::thread::Builder::new()
        .name("sollstice-shortcut-dispatch".into())
        .spawn(move || {
            while let Ok(signal) = rx.recv() {
                match signal {
                    Signal::TestResult { action, ok } => {
                        let _ = app.emit(
                            "shortcut:test_result",
                            serde_json::json!({ "action": action, "ok": ok }),
                        );
                    }
                    other => {
                        if let Some(action) = action_for_signal(&other) {
                            let _ =
                                app.emit("island:control", serde_json::json!({ "action": action }));
                        }
                    }
                }
            }
        })
        .ok();
}

#[cfg(windows)]
mod win_hook {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, SetWindowsHookExW, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
        WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    pub fn key_down(vk: i32) -> bool {
        (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0
    }

    unsafe extern "system" fn hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
        if code >= 0 {
            let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
            let injected = (kb.flags & LLKHF_INJECTED) != 0;
            let msg = wparam as u32;
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            if down || up {
                let vk = kb.vkCode as u16;
                let signals = {
                    let mut eng = engine().lock().unwrap_or_else(|p| p.into_inner());
                    if injected && !eng.allow_injected {
                        (Vec::new(), false)
                    } else {
                        eng.handle_key(vk, down, now_ms())
                    }
                };
                dispatch_signals(signals.0);
                if signals.1 {
                    return 1;
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    pub fn run_hook_thread() {
        unsafe {
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), std::ptr::null_mut(), 0);
            if hook.is_null() {
                HOOK_ACTIVE.store(false, Ordering::SeqCst);
                crate::logging::warn("shortcut", "Global keyboard hook could not be installed");
                return;
            }
            HOOK_ACTIVE.store(true, Ordering::SeqCst);
            let mut msg: windows_sys::Win32::UI::WindowsAndMessaging::MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
        }
    }
}

/// Install the hook and watchdog. Returns false when the platform is not
/// Windows or Windows refuses the hook; shortcuts then show as not registered.
pub fn install(app: tauri::AppHandle, settings: &ShortcutSettings) -> bool {
    if !hooks_supported() {
        return false;
    }
    let allow_injected = allow_injected_from_env();
    {
        let mut eng = engine().lock().unwrap_or_else(|p| p.into_inner());
        eng.set_config(settings, allow_injected);
    }
    #[cfg(windows)]
    {
        let (tx, rx) = mpsc::channel::<Signal>();
        if SIGNAL_TX.set(tx).is_err() {
            return HOOK_ACTIVE.load(Ordering::SeqCst);
        }
        spawn_dispatcher(app, rx);
        std::thread::Builder::new()
            .name("sollstice-shortcut-hook".into())
            .spawn(win_hook::run_hook_thread)
            .ok();
        // Wait briefly so the hot path of startup knows whether the hook works.
        for _ in 0..100 {
            if HOOK_ACTIVE.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::thread::Builder::new()
            .name("sollstice-shortcut-watchdog".into())
            .spawn(|| loop {
                std::thread::sleep(std::time::Duration::from_millis(20));
                let signals = {
                    let mut eng = engine().lock().unwrap_or_else(|p| p.into_inner());
                    eng.tick(now_ms(), win_hook::key_down)
                };
                dispatch_signals(signals);
            })
            .ok();
        HOOK_ACTIVE.load(Ordering::SeqCst)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        false
    }
}

/// Pause or resume Sollstice's shortcut actions. Used while the settings UI records
/// a new key combination so pressed keys never trigger a real capture.
/// Recording is cancelled by `release_all`, which also clears stuck state.
pub fn set_suspended(suspended: bool) {
    let signals = {
        let mut eng = engine().lock().unwrap_or_else(|p| p.into_inner());
        let signals = eng.release_all();
        eng.suspended = suspended;
        signals
    };
    dispatch_signals(signals);
}

pub fn update_config(settings: &ShortcutSettings) {
    let allow_injected = allow_injected_from_env();
    let signals = {
        let mut eng = engine().lock().unwrap_or_else(|p| p.into_inner());
        let signals = eng.release_all();
        eng.set_config(settings, allow_injected);
        signals
    };
    dispatch_signals(signals);
}

pub fn is_hook_active() -> bool {
    HOOK_ACTIVE.load(Ordering::SeqCst)
}

pub fn report(settings: &ShortcutSettings) -> ShortcutReport {
    build_report(settings, is_hook_active())
}

pub fn start_test(action: Action, settings: &ShortcutSettings) -> Result<TestStart, String> {
    let raw = action.accelerator(settings);
    let (parsed, error, _) = validate_shortcut(action, raw, settings);
    let parsed = match (parsed, error) {
        (Some(p), None) => p,
        (_, Some(e)) => return Err(e),
        _ => {
            return Err("This shortcut is turned off. Assign a shortcut before testing it.".into())
        }
    };
    if !is_hook_active() {
        return Err(
            "The global keyboard hook is not running, so shortcuts cannot be tested.".into(),
        );
    }
    let mut eng = engine().lock().unwrap_or_else(|p| p.into_inner());
    eng.begin_test(action, parsed.clone(), now_ms());
    Ok(TestStart {
        action: action.id().to_string(),
        accelerator: parsed.display,
        timeout_ms: TEST_TIMEOUT_MS,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> ShortcutSettings {
        ShortcutSettings::default()
    }

    #[test]
    fn parses_canonical_shortcuts() {
        let p = parse_shortcut("control + alt + space").unwrap();
        assert_eq!(p.display, "Ctrl+Alt+Space");
        assert!(p.mods.ctrl && p.mods.alt && !p.mods.shift && !p.mods.win);
        assert_eq!(p.key, Some(0x20));
        let p = parse_shortcut("Alt+Ctrl").unwrap();
        assert_eq!(p.display, "Ctrl+Alt");
        assert!(p.key.is_none());
        let p = parse_shortcut("Shift+Ctrl+F8").unwrap();
        assert_eq!(p.display, "Ctrl+Shift+F8");
        assert_eq!(p.key, Some(0x77));
    }

    #[test]
    fn rejects_bad_or_unsafe_shortcuts() {
        assert!(parse_shortcut("").is_err());
        assert!(parse_shortcut("K").is_err());
        assert!(parse_shortcut("Alt+X").is_err());
        assert!(parse_shortcut("Ctrl+Alt+X+Y").is_err());
        assert!(parse_shortcut("Ctrl+Nope").is_err());
        assert!(parse_shortcut("Ctrl+F25").is_err());
    }

    #[test]
    fn defaults_are_unique_and_valid() {
        let s = defaults();
        let report = build_report(&s, true);
        for item in &report.shortcuts {
            assert!(item.error.is_none(), "{}: {:?}", item.id, item.error);
            assert!(item.registered, "{} should be registered", item.id);
        }
        assert_eq!(
            s.hold_to_talk, "Ctrl+Alt",
            "default hold chord must stay Ctrl+Alt"
        );
        assert_eq!(s.continuous_conversation, "Ctrl+Win");
        assert_eq!(s.open_island, "Ctrl+Alt+Space");
        assert_eq!(s.interrupt, "Ctrl+Alt+X");
        assert_eq!(s.open_history, "Ctrl+Alt+H");
        // Documented safer alternatives for Office conflicts.
        assert_eq!(s.toggle_mic, "Ctrl+Alt+Shift+M");
        assert_eq!(s.stop_task, "Ctrl+Alt+Shift+S");
    }

    #[test]
    fn validation_flags_duplicates_removal_reserved_and_conflicts() {
        let mut s = defaults();
        s.interrupt = s.open_island.clone();
        let (_, err, _) = validate_shortcut(Action::Interrupt, &s.interrupt, &s);
        assert!(err.unwrap().contains("Open or expand Sollstice"));

        s = defaults();
        s.interrupt.clear();
        let (_, err, _) = validate_shortcut(Action::Interrupt, "", &s);
        assert!(err.is_none());
        let report = build_report(&s, true);
        let removed = report
            .shortcuts
            .iter()
            .find(|x| x.id == "interrupt")
            .unwrap();
        assert!(!removed.active && !removed.registered);

        s = defaults();
        let (_, err, _) = validate_shortcut(Action::OpenIsland, "Ctrl+Alt+Delete", &s);
        assert!(err.unwrap().contains("secure attention"));

        s = defaults();
        let (_, err, warnings) = validate_shortcut(Action::ToggleMic, "Ctrl+Alt+M", &s);
        assert!(err.is_none());
        assert!(warnings.iter().any(|w| w.contains("Word")));

        // Modifier-only chords are only allowed for hold and continuous.
        s = defaults();
        let (parsed, err, _) = validate_shortcut(Action::Interrupt, "Ctrl+Alt+Shift", &s);
        assert!(parsed.is_none());
        assert!(err.unwrap().contains("needs one letter"));
        let (_, err, _) = validate_shortcut(Action::HoldToTalk, "Ctrl", &s);
        assert!(err.unwrap().contains("at least two modifiers"));
    }

    fn engine_with_defaults(allow_injected: bool) -> Engine {
        let mut e = Engine::default();
        e.set_config(&defaults(), allow_injected);
        e
    }

    const VK_LCONTROL: u16 = 0xA2;
    const VK_RCONTROL: u16 = 0xA3;
    const VK_LMENU: u16 = 0xA4;
    const VK_LWIN: u16 = 0x5B;
    const VK_SPACE: u16 = 0x20;
    const VK_X: u16 = 0x58;
    const VK_M: u16 = 0x4D;
    const VK_S: u16 = 0x53;
    const VK_SHIFT: u16 = 0xA0;
    const VK_H: u16 = 0x48;

    fn all_down(_: i32) -> bool {
        true
    }

    #[test]
    fn hold_arms_then_starts_and_release_ends() {
        let mut e = engine_with_defaults(false);
        let (s, _) = e.handle_key(VK_LCONTROL, true, 1000);
        assert!(s.is_empty());
        let (s, _) = e.handle_key(VK_LMENU, true, 1000);
        assert!(s.is_empty());
        assert_eq!(e.tick(1100, all_down), Vec::<Signal>::new());
        assert_eq!(e.tick(1160, all_down), vec![Signal::HoldStart]);
        let (s, _) = e.handle_key(VK_LCONTROL, false, 1500);
        assert_eq!(s, vec![Signal::HoldEnd]);
        assert_eq!(e.tick(1600, all_down), Vec::<Signal>::new());
    }

    #[test]
    fn quick_third_key_cancels_hold_and_runs_chord() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LMENU, true, 0);
        // Space arrives before the 160 ms arm deadline.
        let (s, consume) = e.handle_key(VK_SPACE, true, 80);
        assert_eq!(s, vec![Signal::OpenIsland]);
        assert!(consume, "chord key must be consumed");
        let (s, consume) = e.handle_key(VK_SPACE, false, 120);
        assert!(s.is_empty() && consume, "key-up must be consumed too");
        assert_eq!(e.tick(500, all_down), Vec::<Signal>::new());
    }

    #[test]
    fn missed_key_up_does_not_leave_a_chord_key_swallowed() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LMENU, true, 0);
        let (s, consume) = e.handle_key(VK_SPACE, true, 50);
        assert_eq!(s, vec![Signal::OpenIsland]);
        assert!(consume);
        // Suppose the Space key-up never reached the hook. The watchdog tick
        // notices Space is no longer physically down and clears the eaten key.
        let space_up = |vk: i32| vk != VK_SPACE as i32;
        assert_eq!(e.tick(120, space_up), Vec::<Signal>::new());
        e.handle_key(VK_LCONTROL, false, 200);
        e.handle_key(VK_LMENU, false, 210);
        // Ctrl+Alt+Space again must open the island instead of being eaten.
        e.handle_key(VK_LCONTROL, true, 300);
        e.handle_key(VK_LMENU, true, 300);
        let (s, consume) = e.handle_key(VK_SPACE, true, 320);
        assert_eq!(s, vec![Signal::OpenIsland]);
        assert!(consume);
    }

    #[test]
    fn third_key_after_arm_cancels_active_hold() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LMENU, true, 0);
        assert_eq!(e.tick(200, all_down), vec![Signal::HoldStart]);
        let (s, consume) = e.handle_key(VK_X, true, 300);
        assert_eq!(s, vec![Signal::HoldCancel, Signal::Interrupt]);
        assert!(consume);
        // Releasing modifiers must not emit HoldEnd because the hold was cancelled.
        let (s, _) = e.handle_key(VK_LCONTROL, false, 400);
        assert!(s.is_empty());
    }

    #[test]
    fn continuous_toggles_only_on_clean_tap() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LWIN, true, 10);
        // The tap completes as soon as the required modifiers are no longer held.
        let (s, _) = e.handle_key(VK_LWIN, false, 60);
        assert_eq!(s, vec![Signal::ToggleContinuous]);
        let (s, _) = e.handle_key(VK_LCONTROL, false, 70);
        assert!(s.is_empty());

        // Ctrl+Win+Left (virtual desktop) must not toggle.
        e.handle_key(VK_LCONTROL, true, 100);
        e.handle_key(VK_LWIN, true, 110);
        e.handle_key(VK_LEFT_TEST_VK, true, 120);
        assert_eq!(e.handle_key(0xA2, false, 200).0, Vec::<Signal>::new());
        let (s, _) = e.handle_key(VK_LWIN, false, 210);
        assert!(s.is_empty());
    }

    const VK_LEFT_TEST_VK: u16 = 0x25;

    #[test]
    fn extra_modifier_before_arm_cancels_armed_hold() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LMENU, true, 0);
        e.handle_key(VK_SHIFT, true, 60);
        assert_eq!(e.tick(400, all_down), Vec::<Signal>::new());
        // Ctrl+Alt+Shift+M then fires ToggleMic only.
        let (s, consume) = e.handle_key(VK_M, true, 420);
        assert_eq!(s, vec![Signal::ToggleMic]);
        assert!(consume);
    }

    #[test]
    fn additional_chords_map_to_actions() {
        let mut e = engine_with_defaults(false);
        let check = |e: &mut Engine, key: u16, shift: bool| {
            e.handle_key(VK_LCONTROL, true, 0);
            e.handle_key(VK_LMENU, true, 0);
            if shift {
                e.handle_key(VK_SHIFT, true, 0);
            }
            let (s, consume) = e.handle_key(key, true, 50);
            assert!(consume);
            e.handle_key(key, false, 60);
            e.handle_key(VK_LCONTROL, false, 60);
            e.handle_key(VK_LMENU, false, 60);
            if shift {
                e.handle_key(VK_SHIFT, false, 60);
            }
            s
        };
        assert_eq!(check(&mut e, VK_X, false), vec![Signal::Interrupt]);
        assert_eq!(check(&mut e, VK_M, true), vec![Signal::ToggleMic]);
        assert_eq!(check(&mut e, VK_S, true), vec![Signal::StopTask]);
        assert_eq!(check(&mut e, VK_H, false), vec![Signal::OpenHistory]);
    }

    #[test]
    fn repeats_are_not_dispatched_twice() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LMENU, true, 0);
        let (s, _) = e.handle_key(VK_H, true, 40);
        assert_eq!(s, vec![Signal::OpenHistory]);
        let (s, consume) = e.handle_key(VK_H, true, 60);
        assert!(
            s.is_empty() && consume,
            "auto-repeat of a consumed chord stays consumed"
        );
    }

    #[test]
    fn watchdog_releases_hold_when_keys_vanish() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LMENU, true, 0);
        assert_eq!(e.tick(200, all_down), vec![Signal::HoldStart]);
        // Simulate keys released without the hook seeing the key-up.
        assert_eq!(e.tick(300, |_| false), vec![Signal::HoldEnd]);
        assert_eq!(e.tick(400, all_down), Vec::<Signal>::new());
    }

    #[test]
    fn missed_key_up_does_not_block_the_next_hold() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LMENU, true, 0);
        assert_eq!(e.tick(200, all_down), vec![Signal::HoldStart]);
        // Both keys vanish from the OS without key-up events reaching the hook.
        assert_eq!(e.tick(260, |_| false), vec![Signal::HoldEnd]);
        assert!(e.down.is_empty(), "stale keys must be pruned");
        // The user presses Ctrl+Alt again: a fresh hold must arm and start.
        e.handle_key(VK_LCONTROL, true, 1000);
        e.handle_key(VK_LMENU, true, 1000);
        assert_eq!(e.tick(1200, all_down), vec![Signal::HoldStart]);
    }

    #[test]
    fn watchdog_finishes_a_ctrl_win_tap_when_key_up_is_missed() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LWIN, true, 10);
        // OS says Win was released, but the hook never saw it.
        let still_held = |vk: i32| vk == VK_LCONTROL as i32;
        assert_eq!(e.tick(80, still_held), vec![Signal::ToggleContinuous]);
        assert!(!e.down.contains(&VK_LWIN), "stale Win key must be pruned");
        assert!(
            e.down.contains(&VK_LCONTROL),
            "a genuinely held key stays tracked"
        );
    }

    #[test]
    fn extra_modifier_makes_ctrl_win_dirty() {
        let mut e = engine_with_defaults(false);
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LWIN, true, 10);
        e.handle_key(VK_SHIFT, true, 30);
        let (s, _) = e.handle_key(VK_LWIN, false, 60);
        assert!(s.is_empty());
        let (s, _) = e.handle_key(VK_SHIFT, false, 65);
        assert!(s.is_empty());
        let (s, _) = e.handle_key(VK_LCONTROL, false, 70);
        assert!(s.is_empty());
    }

    #[test]
    fn test_mode_reports_success_and_timeout() {
        let mut e = engine_with_defaults(false);
        let parsed = parse_shortcut("Ctrl+Alt+H").unwrap();
        e.begin_test(Action::OpenHistory, parsed, 0);
        e.handle_key(VK_LCONTROL, true, 10);
        e.handle_key(VK_LMENU, true, 10);
        let (s, consume) = e.handle_key(VK_H, true, 20);
        assert_eq!(
            s,
            vec![Signal::TestResult {
                action: "open_history".into(),
                ok: true
            }]
        );
        assert!(consume);
        // The real action must not fire during a test.
        assert!(!s.contains(&Signal::OpenHistory));

        let parsed = parse_shortcut("Ctrl+Alt").unwrap();
        e = engine_with_defaults(false);
        e.begin_test(Action::HoldToTalk, parsed, 0);
        assert_eq!(
            e.tick(TEST_TIMEOUT_MS + 1, all_down),
            vec![Signal::TestResult {
                action: "hold_to_talk".into(),
                ok: false
            }]
        );
    }

    #[test]
    fn suspended_shortcuts_ignore_keys_until_resumed() {
        let mut e = engine_with_defaults(false);
        e.suspended = true;
        e.handle_key(VK_LCONTROL, true, 0);
        e.handle_key(VK_LMENU, true, 0);
        let (s, consume) = e.handle_key(VK_X, true, 40);
        assert!(
            s.is_empty() && !consume,
            "keys must pass through while recording"
        );
        assert_eq!(e.tick(500, all_down), Vec::<Signal>::new());
        e.handle_key(VK_X, false, 510);
        e.handle_key(VK_LCONTROL, false, 520);
        e.handle_key(VK_LMENU, false, 530);
        let signals = e.release_all();
        assert!(signals.is_empty());
        assert!(!e.suspended);
        // Normal shortcuts work again after resume.
        e.handle_key(VK_LCONTROL, true, 600);
        e.handle_key(VK_LMENU, true, 600);
        assert_eq!(e.tick(800, all_down), vec![Signal::HoldStart]);
    }

    #[test]
    fn injected_keys_can_be_ignored_or_allowed() {
        let mut e = engine_with_defaults(false);
        assert!(!e.allow_injected);
        e = engine_with_defaults(true);
        assert!(e.allow_injected);
        let _ = VK_RCONTROL;
        let _ = VK_SPACE;
    }
}
