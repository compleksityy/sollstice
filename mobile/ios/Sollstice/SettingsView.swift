import SwiftUI
import UIKit

// MARK: - Settings screen

struct SettingsView: View {
    @EnvironmentObject var app: AppState
    @EnvironmentObject var remote: RemoteDesktopController
    @State private var confirmDisconnect = false

    private var appVersion: String {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.0"
        let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "1"
        return "\(version) (\(build))"
    }

    var body: some View {
        NavigationStack {
            Form {
                connectionSection
                remoteSection
                aiSection
                privacySection
                notificationsSection
                appearanceSection
                aboutSection
            }
            .scrollContentBackground(.hidden)
            .background(Color.sBackground)
            .navigationTitle("Settings")
            .task {
                if app.isConnected {
                    await remote.refreshState()
                    await app.refreshModels()
                }
                await app.voice.refreshPermissions()
            }
            .confirmationDialog(
                "Disconnect from \(app.paired?.desktopName ?? "this PC")?",
                isPresented: $confirmDisconnect,
                titleVisibility: .visible
            ) {
                Button("Disconnect & forget this PC", role: .destructive) {
                    app.unpair()
                }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("This removes the device token from the iOS Keychain and returns to pairing. To cut off access on the PC too, revoke this iPhone in Sollstice Desktop → Settings → Mobile Access.")
            }
        }
    }

    // MARK: Connection

    @ViewBuilder
    private var connectionSection: some View {
        Section {
            if let paired = app.paired {
                VStack(alignment: .leading, spacing: 10) {
                    HStack(alignment: .top, spacing: 11) {
                        BrandMark(size: 40)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(paired.desktopName)
                                .font(.system(size: 16, weight: .bold, design: .rounded))
                                .foregroundStyle(Color.sForeground)
                            Text(paired.displayAddress)
                                .font(.system(size: 12.5, design: .monospaced))
                                .foregroundStyle(Color.sMuted)
                            Text("This iPhone: \(paired.deviceName)")
                                .font(.system(size: 12))
                                .foregroundStyle(Color.sMuted)
                        }
                        Spacer(minLength: 4)
                        StatusPill(text: connectionPillText, color: connectionPillColor)
                    }
                    if let status = app.status {
                        VStack(spacing: 6) {
                            MetaRow(label: "Sollstice Desktop", value: "\(status.desktop.version) · protocol \(status.desktop.protocolNumber)")
                            MetaRow(label: "PC address", value: status.server.address ?? paired.displayAddress, monospaced: true)
                            MetaRow(label: "Network mode", value: networkModeLabel(status.server.bindMode))
                            MetaRow(label: "Session expiry", value: "\(status.device.sessionExpireDays) days without use")
                        }
                        .padding(.top, 2)
                    }
                }
                .padding(.vertical, 4)
            }

            if case .reconnecting(_, let reason) = app.connection {
                VStack(alignment: .leading, spacing: 4) {
                    Label("PC offline", systemImage: "wifi.exclamationmark")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(Color.sWarning)
                    Text(reason)
                        .font(.system(size: 12.5))
                        .foregroundStyle(Color.sMuted)
                        .fixedSize(horizontal: false, vertical: true)
                    Text("Sollstice keeps retrying automatically. Check that the PC is on, Sollstice Desktop is running, Mobile Access is enabled, and Tailscale is connected on both devices.")
                        .font(.system(size: 12.5))
                        .foregroundStyle(Color.sMuted)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.vertical, 2)
            }

            if case .kicked(let message) = app.connection {
                VStack(alignment: .leading, spacing: 4) {
                    Label("Disconnected from the PC", systemImage: "bolt.slash.fill")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(Color.sEmber)
                    Text(message)
                        .font(.system(size: 12.5))
                        .foregroundStyle(Color.sMuted)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.vertical, 2)
            }

            Button {
                app.reconnect()
                Haptics.tap(app.prefs.hapticsEnabled)
            } label: {
                Label(
                    app.connection == .connected ? "Reconnect now" : "Reconnect to \(app.paired?.desktopName ?? "PC")",
                    systemImage: "arrow.clockwise"
                )
                .foregroundStyle(Color.sEmber)
            }
            .disabled(app.connection == .connecting)

            Button {
                app.showPairSheet = true
            } label: {
                Label("Pair another desktop", systemImage: "qrcode.viewfinder")
                    .foregroundStyle(Color.sEmber)
            }

            Button(role: .destructive) {
                confirmDisconnect = true
            } label: {
                Label("Disconnect & forget this PC", systemImage: "trash")
            }
        } header: {
            SectionLabel("Connection")
        } footer: {
            Text("Sollstice Mobile talks directly to Sollstice Desktop over your Tailscale tailnet or local network. Each iPhone has its own revocable device token stored in the iOS Keychain.")
                .font(.system(size: 12))
                .foregroundStyle(Color.sMuted)
        }
        .listRowBackground(Color.sCard)
    }

    private var connectionPillText: String {
        switch app.connection {
        case .connected: return "Connected"
        case .connecting: return "Connecting"
        case .reconnecting: return "Offline"
        case .kicked: return "Disconnected"
        case .unpaired: return "Not paired"
        }
    }

    private var connectionPillColor: Color {
        switch app.connection {
        case .connected: return .sSuccess
        case .connecting, .reconnecting: return .sWarning
        case .kicked: return .sEmber
        case .unpaired: return .sMuted
        }
    }

    private func networkModeLabel(_ mode: String?) -> String {
        switch mode?.lowercased() {
        case "tailscale": return "Tailscale (private tailnet)"
        case "localhost": return "Localhost (testing only)"
        case "custom": return "Custom private address"
        default: return mode ?? "Tailscale"
        }
    }

    // MARK: Remote desktop

    @ViewBuilder
    private var remoteSection: some View {
        Section {
            RemoteDesktopSettingsRows()
        } header: {
            SectionLabel("Remote desktop")
        } footer: {
            Text("Stream quality, resolution and frame rate change the live stream immediately. Gestures: tap = click, double-tap = double-click, long-press = right-click, one-finger drag = move / drag & drop, two-finger drag = scroll.")
                .font(.system(size: 12))
                .foregroundStyle(Color.sMuted)
        }
        .listRowBackground(Color.sCard)
    }

    // MARK: AI

    @ViewBuilder
    private var aiSection: some View {
        Section {
            if let models = app.models {
                HStack(spacing: 8) {
                    Text("Ollama on your PC")
                        .font(.system(size: 15))
                    Spacer()
                    StatusPill(
                        text: models.ollama.connected ? "Connected" : "Offline",
                        color: models.ollama.connected ? .sSuccess : .sDanger
                    )
                }
                if let version = models.ollama.version, models.ollama.connected {
                    MetaRow(label: "Ollama version", value: version)
                }
                if !models.ollama.connected, let error = models.ollama.error, !error.isEmpty {
                    Text(error)
                        .font(.system(size: 12.5))
                        .foregroundStyle(Color.sMuted)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if models.provider == "ollama" {
                    Picker(
                        "Selected model",
                        selection: Binding(
                            get: { models.selected },
                            set: { value in
                                guard value != models.selected else { return }
                                Task { await app.switchModel(value) }
                            }
                        )
                    ) {
                        if !models.selected.isEmpty && !models.ollama.models.contains(where: { $0.name == models.selected }) {
                            Text(models.selected).tag(models.selected)
                        }
                        ForEach(models.ollama.models) { model in
                            Text(model.name).tag(model.name)
                        }
                    }
                    .pickerStyle(.menu)
                    .tint(Color.sEmber)
                } else {
                    MetaRow(label: "Selected model", value: models.selected, monospaced: true)
                    Text("The PC currently uses the cloud provider. Switch Sollstice Desktop to Ollama to pick a local model from this iPhone.")
                        .font(.system(size: 12.5))
                        .foregroundStyle(Color.sMuted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else {
                HStack {
                    ProgressView().scaleEffect(0.8)
                    Text("Reading models from your PC…")
                        .font(.system(size: 14))
                        .foregroundStyle(Color.sMuted)
                }
            }

            Button {
                Task { await app.refreshModels() }
            } label: {
                Label("Refresh models", systemImage: "arrow.clockwise")
                    .foregroundStyle(Color.sEmber)
            }
            .disabled(!app.isConnected)

            Picker(
                "Default conversation",
                selection: Binding(
                    get: { app.prefs.defaultConversationId ?? "" },
                    set: { value in app.prefs.defaultConversationId = value.isEmpty ? nil : value }
                )
            ) {
                Text("Most recent").tag("")
                if let defaultId = app.prefs.defaultConversationId,
                   !app.conversations.contains(where: { $0.id == defaultId }) {
                    Text("Saved conversation").tag(defaultId)
                }
                ForEach(app.conversations) { conversation in
                    Text(conversation.displayTitle).tag(conversation.id)
                }
            }
            .pickerStyle(.menu)
            .tint(Color.sEmber)

            Toggle("Stream replies as they generate", isOn: $app.prefs.streamingEnabled)
                .tint(Color.sEmber)
            Toggle("Sync conversations with the PC", isOn: $app.prefs.autoSyncConversations)
                .tint(Color.sEmber)
            Toggle("Let the agent use tools by default", isOn: $app.prefs.useToolsByDefault)
                .tint(Color.sEmber)
            Toggle("Share the screen with each message by default", isOn: $app.prefs.useScreenByDefault)
                .tint(Color.sEmber)
            Toggle("Read replies aloud", isOn: $app.prefs.autoSpeak)
                .tint(Color.sEmber)
        } header: {
            SectionLabel("AI")
        } footer: {
            Text("All inference runs on your PC with Ollama. The iPhone only sends prompts and shows replies. Conversation history is the same database Sollstice Desktop uses. Every sensitive agent action still asks for approval unless Auto-Allow Permissions is enabled on the PC.")
                .font(.system(size: 12))
                .foregroundStyle(Color.sMuted)
        }
        .listRowBackground(Color.sCard)

        if let models = app.models, !models.ollama.models.isEmpty {
            Section {
                ForEach(models.ollama.models) { model in
                    Button {
                        guard model.name != models.selected, models.provider == "ollama" else { return }
                        Task { await app.switchModel(model.name) }
                    } label: {
                        HStack(alignment: .top, spacing: 9) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(model.name)
                                    .font(.system(size: 14, weight: model.name == models.selected ? .semibold : .regular, design: .monospaced))
                                    .foregroundStyle(Color.sForeground)
                                    .multilineTextAlignment(.leading)
                                if !model.sizeLabel.isEmpty {
                                    Text(model.sizeLabel)
                                        .font(.system(size: 11.5))
                                        .foregroundStyle(Color.sMuted)
                                }
                            }
                            Spacer(minLength: 4)
                            if model.supportsVision {
                                StatusPill(text: "VISION", color: .sEmber)
                            }
                            if model.name == models.selected {
                                Image(systemName: "checkmark.circle.fill")
                                    .foregroundStyle(Color.sEmber)
                            }
                        }
                        .padding(.vertical, 2)
                    }
                    .buttonStyle(.plain)
                    .disabled(models.provider != "ollama")
                }
            } header: {
                SectionLabel("Installed models on your PC (\(models.ollama.models.count))")
            }
            .listRowBackground(Color.sCard)
        }
    }

    // MARK: Privacy

    @ViewBuilder
    private var privacySection: some View {
        Section {
            Toggle("Allow screen streaming on this iPhone", isOn: $app.prefs.allowScreenStreaming)
                .tint(Color.sEmber)

            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Microphone & speech")
                        .font(.system(size: 15))
                    Text(voicePermissionLabel)
                        .font(.system(size: 12))
                        .foregroundStyle(Color.sMuted)
                }
                Spacer()
                StatusPill(
                    text: voiceAuthorized ? "Allowed" : "Off",
                    color: voiceAuthorized ? .sSuccess : .sWarning
                )
            }
            if !voiceAuthorized {
                Button {
                    Task { await app.voice.requestPermissions() }
                } label: {
                    Label("Allow microphone & speech recognition", systemImage: "mic.fill")
                        .foregroundStyle(Color.sEmber)
                }
            }

            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text("Screen capture on the PC")
                        .font(.system(size: 15))
                    Spacer()
                    if let permissions = app.status?.permissions {
                        StatusPill(
                            text: permissions.screenCapture ? "Allowed" : "Blocked",
                            color: permissions.screenCapture ? .sSuccess : .sDanger
                        )
                    } else {
                        Text("—").foregroundStyle(Color.sMuted)
                    }
                }
                if let permissions = app.status?.permissions {
                    Text("Auto-Allow Permissions: \(permissions.autoAllowPermissions ? "On" : "Off") · Clicks: \(permissions.confirmClicks ? "Ask" : "Allow") · Typing: \(permissions.confirmTyping ? "Ask" : "Allow") · Launching apps: \(permissions.confirmLaunch ? "Ask" : "Allow") · Files: \(permissions.confirmFiles ? "Ask" : "Allow")")
                        .font(.system(size: 12))
                        .foregroundStyle(Color.sMuted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            if let paired = app.paired {
                VStack(alignment: .leading, spacing: 6) {
                    MetaRow(label: "Device", value: paired.deviceName)
                    MetaRow(label: "Device ID", value: String(paired.deviceId.prefix(13)) + "…", monospaced: true)
                    MetaRow(label: "Paired", value: SollsticeFormat.dayAndTime(ISO8601DateFormatter().string(from: paired.pairedAt)))
                    if let status = app.status {
                        MetaRow(label: "Session expiry", value: "\(status.device.sessionExpireDays) days without use")
                    }
                }
                .padding(.vertical, 2)
            }
        } header: {
            SectionLabel("Privacy")
        } footer: {
            Text("Live frames are decoded in memory only and are never recorded, saved to Photos or written to disk. Streaming pauses automatically for Windows security screens (UAC, sign-in, lock). Permission switches are controlled on the PC in Sollstice Desktop → Settings → Privacy; the iPhone never changes them or auto-approves destructive actions. Revoke this device in Sollstice Desktop → Settings → Mobile Access.")
                .font(.system(size: 12))
                .foregroundStyle(Color.sMuted)
        }
        .listRowBackground(Color.sCard)
    }

    private var voiceAuthorized: Bool {
        app.voice.permissionChecked && app.voice.speechAuthorized && app.voice.micAuthorized
    }

    private var voicePermissionLabel: String {
        if !app.voice.permissionChecked { return "Checking permission…" }
        if !app.voice.speechAuthorized && !app.voice.micAuthorized { return "Speech recognition and microphone are off" }
        if !app.voice.speechAuthorized { return "Speech recognition is off" }
        if !app.voice.micAuthorized { return "Microphone is off" }
        return "Ready for voice input. Used only while you hold the mic."
    }

    // MARK: Notifications

    @ViewBuilder
    private var notificationsSection: some View {
        Section {
            Toggle("Task finished", isOn: $app.prefs.notifyTaskFinished)
                .tint(Color.sEmber)
            Toggle("Approval needed", isOn: $app.prefs.notifyApproval)
                .tint(Color.sEmber)
            Toggle("PC disconnected or reconnected", isOn: $app.prefs.notifyDisconnects)
                .tint(Color.sEmber)
            Toggle("Task failed", isOn: $app.prefs.notifyFailures)
                .tint(Color.sEmber)
            Button {
                app.notifications.requestAuthorization()
            } label: {
                Label("Allow iOS notifications", systemImage: "bell.badge")
                    .foregroundStyle(Color.sEmber)
            }
        } header: {
            SectionLabel("Notifications")
        } footer: {
            Text("Local notifications only — nothing is sent through a push server. They appear when the app is not open on screen, and Sollstice skips them when you are already looking at the chat.")
                .font(.system(size: 12))
                .foregroundStyle(Color.sMuted)
        }
        .listRowBackground(Color.sCard)
    }

    // MARK: Appearance

    @ViewBuilder
    private var appearanceSection: some View {
        Section {
            Picker("Theme", selection: $app.prefs.theme) {
                ForEach(ThemeChoice.allCases) { choice in
                    Text(choice.label).tag(choice)
                }
            }
            .pickerStyle(.segmented)
            Toggle("Haptic feedback", isOn: $app.prefs.hapticsEnabled)
                .tint(Color.sEmber)
            Toggle("Compact messages", isOn: $app.prefs.compactMessages)
                .tint(Color.sEmber)
        } header: {
            SectionLabel("Appearance")
        } footer: {
            Text("Sollstice uses the same ember accent, dark surfaces and warm light palette as Sollstice Desktop.")
                .font(.system(size: 12))
                .foregroundStyle(Color.sMuted)
        }
        .listRowBackground(Color.sCard)
    }

    // MARK: About

    @ViewBuilder
    private var aboutSection: some View {
        Section {
            MetaRow(label: "Sollstice Mobile", value: appVersion)
            MetaRow(label: "Mobile Access protocol", value: "1")
            if let status = app.status {
                MetaRow(label: "Desktop app", value: "\(status.desktop.app) \(status.desktop.version)")
                MetaRow(label: "PC", value: status.desktop.name)
            }
        } header: {
            SectionLabel("About")
        } footer: {
            Text("Local-first. No Sollstice account, no cloud relay, no telemetry. Pairing codes, device tokens and live video stay between your iPhone and your PC.")
                .font(.system(size: 12))
                .foregroundStyle(Color.sMuted)
        }
        .listRowBackground(Color.sCard)
    }
}

// MARK: - Reusable remote desktop settings (also shown from Desktop → Quality)

struct RemoteDesktopSettingsRows: View {
    @EnvironmentObject var app: AppState
    @EnvironmentObject var remote: RemoteDesktopController

    private var defaultMonitorBinding: Binding<Int> {
        Binding(
            get: {
                let value = app.prefs.defaultMonitor
                if value >= 0 && remote.monitors.indices.contains(value) { return value }
                return -1
            },
            set: { app.prefs.defaultMonitor = $0 }
        )
    }

    var body: some View {
        Picker("Default monitor", selection: defaultMonitorBinding) {
            Text("Active display").tag(-1)
            ForEach(remote.monitors.indices, id: \.self) { index in
                Text("\(remote.monitors[index].name) — \(remote.monitors[index].subtitle)").tag(index)
            }
        }
        .pickerStyle(.menu)
        .tint(Color.sEmber)

        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("Streaming quality")
                    .font(.system(size: 15))
                Spacer()
                Text("\(app.prefs.streamQuality)%")
                    .font(.system(size: 13, weight: .semibold, design: .monospaced))
                    .foregroundStyle(Color.sEmber)
            }
            Slider(
                value: Binding(
                    get: { Double(app.prefs.streamQuality) },
                    set: { app.prefs.streamQuality = min(90, max(35, Int($0.rounded()))) }
                ),
                in: 35...90,
                step: 5
            )
            .tint(Color.sEmber)
            Text(app.prefs.streamQuality >= 80 ? "Sharper text and images. Uses more mobile data." : (app.prefs.streamQuality <= 45 ? "Light on mobile data. Good for slow links." : "Balanced JPEG quality for remote control."))
                .font(.system(size: 11.5))
                .foregroundStyle(Color.sMuted)
        }
        .padding(.vertical, 2)

        Picker("Resolution", selection: $app.prefs.streamResolution) {
            ForEach(Preferences.resolutionOptions, id: \.self) { width in
                Text(label(forResolution: width)).tag(width)
            }
        }
        .pickerStyle(.menu)
        .tint(Color.sEmber)

        Picker("Frame rate", selection: $app.prefs.streamFPS) {
            ForEach(Preferences.fpsOptions, id: \.self) { fps in
                Text("\(fps) frames per second").tag(fps)
            }
        }
        .pickerStyle(.menu)
        .tint(Color.sEmber)

        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("Pointer sensitivity")
                    .font(.system(size: 15))
                Spacer()
                Text(String(format: "%.1f×", app.prefs.mouseSensitivity))
                    .font(.system(size: 13, weight: .semibold, design: .monospaced))
                    .foregroundStyle(Color.sEmber)
            }
            Slider(value: $app.prefs.mouseSensitivity, in: 0.5...2.0, step: 0.1)
                .tint(Color.sEmber)
            Text("Scales pointer travel during one-finger drags. Tap and click always hit the exact touched pixel.")
                .font(.system(size: 11.5))
                .foregroundStyle(Color.sMuted)
        }
        .padding(.vertical, 2)

        Toggle("Tap to click", isOn: $app.prefs.tapToClick)
            .tint(Color.sEmber)
        Toggle("Double-tap for double-click", isOn: $app.prefs.doubleTapDoubleClick)
            .tint(Color.sEmber)
        Toggle("Long-press for right-click", isOn: $app.prefs.longPressRightClick)
            .tint(Color.sEmber)
        Toggle("One-finger drag moves and drags & drops", isOn: $app.prefs.dragToMove)
            .tint(Color.sEmber)
        Toggle("Two-finger drag scrolls", isOn: $app.prefs.twoFingerScroll)
            .tint(Color.sEmber)
        Toggle("Invert scroll direction", isOn: $app.prefs.invertScroll)
            .tint(Color.sEmber)
    }

    private func label(forResolution width: Int) -> String {
        switch width {
        case 640: return "640 px · Data saver"
        case 960: return "960 px · Balanced"
        case 1280: return "1280 px · Sharp"
        case 1920: return "1920 px · Full HD"
        default: return "\(width) px"
        }
    }
}

struct RemoteSettingsSheet: View {
    @EnvironmentObject var app: AppState
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    RemoteDesktopSettingsRows()
                } header: {
                    SectionLabel("Live stream & touch gestures")
                } footer: {
                    Text("Changes apply to the running screen stream immediately. Lower resolution, frame rate and quality if the connection is slow.")
                        .font(.system(size: 12))
                        .foregroundStyle(Color.sMuted)
                }
                .listRowBackground(Color.sCard)
            }
            .scrollContentBackground(.hidden)
            .background(Color.sBackground)
            .navigationTitle("Stream & gestures")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        .tint(Color.sEmber)
    }
}
