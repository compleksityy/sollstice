import SwiftUI
import UIKit

// MARK: - Modifier keys

enum RemoteModifier: String, CaseIterable, Identifiable {
    case ctrl = "CTRL"
    case alt = "ALT"
    case shift = "SHIFT"
    case win = "WIN"

    var id: String { rawValue }

    var label: String {
        switch self {
        case .ctrl: return "Ctrl"
        case .alt: return "Alt"
        case .shift: return "Shift"
        case .win: return "Win"
        }
    }

    static let sendOrder: [RemoteModifier] = [.ctrl, .alt, .shift, .win]
}

// MARK: - On-screen keyboard panel

struct RemoteKeyPanel: View {
    @EnvironmentObject var app: AppState
    @EnvironmentObject var remote: RemoteDesktopController
    var onClose: (() -> Void)? = nil
    @State private var modifiers: Set<RemoteModifier> = []
    @State private var showFKeys = false

    private let specialKeys: [(label: String, command: String)] = [
        ("Esc", "ESC"),
        ("Tab", "TAB"),
        ("Enter", "ENTER"),
        ("Space", "SPACE"),
        ("⌫", "BACKSPACE"),
        ("Del", "DELETE"),
        ("Ins", "INSERT"),
        ("←", "LEFT"),
        ("↑", "UP"),
        ("↓", "DOWN"),
        ("→", "RIGHT"),
        ("Home", "HOME"),
        ("End", "END"),
        ("PgUp", "PAGEUP"),
        ("PgDn", "PAGEDOWN")
    ]

    private let shortcuts: [(label: String, command: String)] = [
        ("Ctrl + C", "CTRL+C"),
        ("Ctrl + V", "CTRL+V"),
        ("Ctrl + X", "CTRL+X"),
        ("Ctrl + Z", "CTRL+Z"),
        ("Ctrl + Y", "CTRL+Y"),
        ("Ctrl + A", "CTRL+A"),
        ("Ctrl + S", "CTRL+S"),
        ("Ctrl + F", "CTRL+F"),
        ("Alt + Tab", "ALT+TAB"),
        ("Alt + F4", "ALT+F4"),
        ("Win + D", "WIN+D"),
        ("Win + E", "WIN+E"),
        ("Win + R", "WIN+R"),
        ("Ctrl + Shift + Esc", "CTRL+SHIFT+ESC")
    ]

    private var comboPreview: String {
        let mods = RemoteModifier.sendOrder.filter { modifiers.contains($0) }.map(\.rawValue)
        return (mods + ["…"]).joined(separator: "+")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text("KEYS")
                    .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                    .tracking(1.0)
                    .foregroundStyle(Color.sMuted)
                Spacer()
                Button(showFKeys ? "Hide F1–F12" : "F1–F12") {
                    showFKeys.toggle()
                }
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Color.sEmber)
                if let onClose {
                    Button("Done") { onClose() }
                        .font(.system(size: 12.5, weight: .bold))
                        .foregroundStyle(Color.sEmber)
                }
            }

            HStack(spacing: 6) {
                ForEach(RemoteModifier.allCases) { modifier in
                    modifierButton(modifier)
                }
                Spacer(minLength: 0)
                if !modifiers.isEmpty {
                    Button("Clear") { modifiers.removeAll() }
                        .font(.system(size: 11.5, weight: .semibold))
                        .foregroundStyle(Color.sMuted)
                }
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(specialKeys.indices, id: \.self) { index in
                        keyButton(specialKeys[index].label, command: specialKeys[index].command)
                    }
                }
            }

            if showFKeys {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(1...12, id: \.self) { number in
                            keyButton("F\(number)", command: "F\(number)")
                        }
                    }
                }
            }

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(shortcuts.indices, id: \.self) { index in
                        shortcutButton(shortcuts[index].label, command: shortcuts[index].command)
                    }
                }
            }

            Text(modifiers.isEmpty
                 ? "Sticky modifiers: tap Ctrl, Alt, Shift or Win, then a key. Any key press takes manual control and pauses AI actions."
                 : "Next key sends \(comboPreview)")
                .font(.system(size: 11))
                .foregroundStyle(Color.sMuted)
                .lineLimit(2)
        }
        .padding(.horizontal, 10)
        .padding(.top, 8)
        .padding(.bottom, 6)
        .background(Color.sCard)
        .overlay(alignment: .top) { Rectangle().fill(Color.sBorder).frame(height: 1) }
    }

    private func modifierButton(_ modifier: RemoteModifier) -> some View {
        let active = modifiers.contains(modifier)
        return Button {
            if active {
                modifiers.remove(modifier)
            } else {
                modifiers.insert(modifier)
            }
            Haptics.selection(app.prefs.hapticsEnabled)
        } label: {
            Text(modifier.label)
                .font(.system(size: 12.5, weight: .bold, design: .monospaced))
                .foregroundStyle(active ? Color.sOnEmber : Color.sForeground)
                .padding(.horizontal, 11)
                .padding(.vertical, 7)
                .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(active ? Color.sEmber : Color.sElevated))
                .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(active ? Color.sEmber : Color.sBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(modifier.label) modifier\(active ? ", on" : "")")
    }

    private func keyButton(_ label: String, command: String) -> some View {
        Button {
            send(command: command, includeModifiers: true)
        } label: {
            Text(label)
                .font(.system(size: 12.5, weight: .semibold, design: .monospaced))
                .foregroundStyle(Color.sForeground)
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.sElevated))
                .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Key \(label)")
    }

    private func shortcutButton(_ label: String, command: String) -> some View {
        Button {
            send(command: command, includeModifiers: false)
        } label: {
            Text(label)
                .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                .foregroundStyle(Color.sEmber)
                .padding(.horizontal, 9)
                .padding(.vertical, 6)
                .background(Capsule().fill(Color.sEmber.opacity(0.11)))
                .overlay(Capsule().strokeBorder(Color.sEmber.opacity(0.25), lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    private func send(command: String, includeModifiers: Bool) {
        var parts: [String] = []
        if includeModifiers {
            parts = RemoteModifier.sendOrder.filter { modifiers.contains($0) }.map(\.rawValue)
        }
        let finalKey = command.contains("+") ? command : command.uppercased()
        if command.contains("+") {
            parts = []
        }
        parts.append(finalKey)
        remote.pressKey(parts.joined(separator: "+"))
        modifiers.removeAll()
        Haptics.tap(app.prefs.hapticsEnabled)
    }
}

// MARK: - Type-into-PC bar

struct RemoteTypeBar: View {
    @EnvironmentObject var app: AppState
    @EnvironmentObject var remote: RemoteDesktopController
    @State private var text = ""
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 8) {
            TextField("Type into the PC, then Send…", text: $text)
                .font(.system(size: 15))
                .foregroundStyle(Color.sForeground)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.send)
                .focused($focused)
                .onSubmit(send)
                .padding(.horizontal, 11)
                .padding(.vertical, 8)
                .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Color.sElevated))
                .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
            Button(action: send) {
                Image(systemName: "arrow.right.circle.fill")
                    .font(.system(size: 28))
                    .foregroundStyle(canSend ? Color.sEmber : Color.sMuted.opacity(0.45))
            }
            .buttonStyle(.plain)
            .disabled(!canSend)
            .accessibilityLabel("Type text on the PC")
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .background(Color.sBackground)
        .overlay(alignment: .top) { Rectangle().fill(Color.sBorder).frame(height: 1) }
        .onAppear {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                focused = true
            }
        }
    }

    private var canSend: Bool {
        !text.isEmpty && app.isConnected
    }

    private func send() {
        guard canSend else { return }
        let value = text
        text = ""
        remote.typeText(value)
        Haptics.tap(app.prefs.hapticsEnabled)
    }
}

// MARK: - Apps sheet

struct AppsSheet: View {
    @EnvironmentObject var app: AppState
    @EnvironmentObject var remote: RemoteDesktopController
    @Environment(\.dismiss) private var dismiss
    @Binding var showKeys: Bool
    @State private var name = ""
    @FocusState private var focused: Bool

    private let suggestions = ["Calculator", "Paint", "Notepad", "File Explorer", "Command Prompt"]

    var body: some View {
        NavigationStack {
            ZStack {
                Color.sBackground.ignoresSafeArea()
                ScrollView {
                    VStack(spacing: 14) {
                        if let error = remote.inputError {
                            MessageBanner(kind: .error, text: error, onDismiss: { remote.inputError = nil })
                        }
                        if let notice = remote.notice {
                            MessageBanner(kind: .notice, text: notice, onDismiss: { remote.notice = nil })
                        }

                        CardView {
                            VStack(alignment: .leading, spacing: 11) {
                                SectionLabel("Launch an application on your PC")
                                TextField("Application name", text: $name)
                                    .textInputAutocapitalization(.words)
                                    .autocorrectionDisabled()
                                    .submitLabel(.go)
                                    .focused($focused)
                                    .onSubmit(launch)
                                    .padding(11)
                                    .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Color.sElevated))
                                    .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
                                Button(action: launch) {
                                    HStack(spacing: 7) {
                                        if remote.isBusy {
                                            ProgressView().tint(Color.sOnEmber).scaleEffect(0.8)
                                        } else {
                                            Image(systemName: "play.fill")
                                        }
                                        Text(remote.isBusy ? "Launching…" : "Launch on PC")
                                    }
                                    .frame(maxWidth: .infinity)
                                }
                                .buttonStyle(EmberButtonStyle())
                                .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || remote.isBusy)
                                .opacity(name.trimmingCharacters(in: .whitespaces).isEmpty ? 0.55 : 1)
                                Text("Sollstice Mobile launches registered Windows applications directly. Programs found only on disk stay behind the agent's approval gate — ask Sollstice in Chat instead.")
                                    .font(.system(size: 12.5))
                                    .foregroundStyle(Color.sMuted)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }

                        CardView {
                            VStack(alignment: .leading, spacing: 10) {
                                SectionLabel("Quick launch")
                                LazyVGrid(columns: [GridItem(.adaptive(minimum: 130), spacing: 8)], spacing: 8) {
                                    ForEach(suggestions, id: \.self) { suggestion in
                                        Button {
                                            name = suggestion
                                            launch()
                                        } label: {
                                            Text(suggestion)
                                                .lineLimit(1)
                                                .frame(maxWidth: .infinity)
                                        }
                                        .buttonStyle(SoftButtonStyle(compact: true))
                                        .disabled(remote.isBusy)
                                    }
                                }
                            }
                        }

                        if let active = remote.activeWindow {
                            CardView {
                                VStack(alignment: .leading, spacing: 6) {
                                    SectionLabel("In front right now")
                                    Text(active.title)
                                        .font(.system(size: 15, weight: .semibold, design: .rounded))
                                        .foregroundStyle(Color.sForeground)
                                        .fixedSize(horizontal: false, vertical: true)
                                    Text(active.app)
                                        .font(.system(size: 12, design: .monospaced))
                                        .foregroundStyle(Color.sMuted)
                                }
                            }
                        }
                    }
                    .padding(14)
                }
                .scrollDismissesKeyboard(.interactively)
            }
            .navigationTitle("Open an app")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { dismiss() }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Keys") {
                        dismiss()
                        showKeys = true
                    }
                    .font(.system(size: 13, weight: .semibold))
                }
            }
            .onAppear {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                    focused = true
                }
            }
        }
        .tint(Color.sEmber)
    }

    private func launch() {
        let target = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !target.isEmpty, !remote.isBusy else { return }
        focused = false
        remote.launch(target)
        name = ""
    }
}

// MARK: - Windows sheet

struct WindowsSheet: View {
    @EnvironmentObject var app: AppState
    @EnvironmentObject var remote: RemoteDesktopController
    @Environment(\.dismiss) private var dismiss
    @State private var pendingClose: OpenWindowInfo?

    var body: some View {
        NavigationStack {
            ZStack {
                Color.sBackground.ignoresSafeArea()
                ScrollView {
                    VStack(spacing: 12) {
                        if let error = remote.inputError {
                            MessageBanner(kind: .error, text: error, onDismiss: { remote.inputError = nil })
                        }
                        if let notice = remote.notice {
                            MessageBanner(kind: .notice, text: notice, onDismiss: { remote.notice = nil })
                        }

                        if let active = remote.activeWindow {
                            CardView(padding: 13) {
                                HStack(spacing: 10) {
                                    IconBadge(systemName: "macwindow", tint: .sEmber)
                                    VStack(alignment: .leading, spacing: 2) {
                                        SectionLabel("In front right now")
                                        Text(active.title)
                                            .font(.system(size: 14, weight: .semibold, design: .rounded))
                                            .foregroundStyle(Color.sForeground)
                                            .lineLimit(2)
                                        Text(active.app)
                                            .font(.system(size: 11.5, design: .monospaced))
                                            .foregroundStyle(Color.sMuted)
                                    }
                                    Spacer(minLength: 0)
                                }
                            }
                        }

                        HStack {
                            SectionLabel("Open windows (\(remote.windows.count))")
                            Spacer()
                        }
                        .padding(.top, 4)

                        if remote.windows.isEmpty {
                            EmptyStateView(
                                icon: "macwindow.on.rectangle",
                                title: "No open windows",
                                message: "Open an application on the PC or launch one from the Apps panel. Pull down to refresh the list."
                            )
                        } else {
                            ForEach(remote.windows) { window in
                                windowRow(window)
                            }
                        }
                    }
                    .padding(14)
                }
                .refreshable { await remote.refreshState() }
            }
            .navigationTitle("Windows")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { dismiss() }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        Task { await remote.refreshState() }
                    } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .accessibilityLabel("Refresh windows")
                }
            }
            .task { await remote.refreshState() }
            .confirmationDialog(
                "Close “\(pendingClose?.title ?? "window")”?",
                isPresented: Binding(
                    get: { pendingClose != nil },
                    set: { if !$0 { pendingClose = nil } }
                ),
                titleVisibility: .visible
            ) {
                Button("Close window", role: .destructive) {
                    if let window = pendingClose {
                        remote.windowAction("close", match: window.title)
                    }
                    pendingClose = nil
                }
                Button("Cancel", role: .cancel) { pendingClose = nil }
            } message: {
                Text("Sollstice sends a normal close request. The app may still ask to save unsaved work on the PC.")
            }
        }
        .tint(Color.sEmber)
    }

    private func windowRow(_ window: OpenWindowInfo) -> some View {
        let isActive = remote.activeWindow?.title == window.title && remote.activeWindow?.app == window.app
        return HStack(spacing: 10) {
            Button {
                remote.windowAction("focus", match: window.title)
                Task {
                    try? await Task.sleep(nanoseconds: 500_000_000)
                    await remote.refreshState()
                }
                Haptics.tap(app.prefs.hapticsEnabled)
            } label: {
                HStack(spacing: 10) {
                    IconBadge(systemName: "macwindow", tint: isActive ? .sEmber : .sMuted)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(window.title)
                            .font(.system(size: 14, weight: .semibold, design: .rounded))
                            .foregroundStyle(Color.sForeground)
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                        Text(window.app)
                            .font(.system(size: 11.5, design: .monospaced))
                            .foregroundStyle(Color.sMuted)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Menu {
                Button {
                    remote.windowAction("focus", match: window.title)
                } label: {
                    Label("Switch to window", systemImage: "arrow.up.forward.app")
                }
                Button {
                    remote.windowAction("minimize", match: window.title)
                } label: {
                    Label("Minimize", systemImage: "minus.circle")
                }
                Button {
                    remote.windowAction("maximize", match: window.title)
                } label: {
                    Label("Maximize", systemImage: "arrow.up.left.and.arrow.down.right")
                }
                Button {
                    remote.windowAction("restore", match: window.title)
                } label: {
                    Label("Restore", systemImage: "arrow.down.right.and.arrow.up.left")
                }
                Button {
                    remote.resizeWindow(window)
                } label: {
                    Label("Resize to 72%", systemImage: "rectangle.resize")
                }
                Divider()
                Button(role: .destructive) {
                    pendingClose = window
                } label: {
                    Label("Close window", systemImage: "xmark.circle")
                }
            } label: {
                Image(systemName: "ellipsis.circle")
                    .font(.system(size: 20, weight: .medium))
                    .foregroundStyle(Color.sMuted)
                    .frame(width: 38, height: 38)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("Window actions for \(window.title)")
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(RoundedRectangle(cornerRadius: 13, style: .continuous).fill(Color.sCard))
        .overlay(
            RoundedRectangle(cornerRadius: 13, style: .continuous)
                .strokeBorder(isActive ? Color.sEmber.opacity(0.45) : Color.sBorder, lineWidth: 1)
        )
    }
}
