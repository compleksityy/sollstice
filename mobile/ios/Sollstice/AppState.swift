import Combine
import Foundation
import SwiftUI
import UIKit

// MARK: - Basic UI types

enum AppTab: Hashable {
    case chat
    case desktop
    case activity
    case settings
}

enum ThemeChoice: String, CaseIterable, Identifiable {
    case system
    case dark
    case light

    var id: String { rawValue }

    var label: String {
        switch self {
        case .system: return "System"
        case .dark: return "Dark"
        case .light: return "Light"
        }
    }

    var colorScheme: ColorScheme? {
        switch self {
        case .system: return nil
        case .dark: return .dark
        case .light: return .light
        }
    }
}

enum ConnectionState: Equatable {
    case unpaired
    case connecting
    case connected
    case reconnecting(attempt: Int, reason: String)
    case kicked(String)

    var isConnected: Bool {
        if case .connected = self { return true }
        return false
    }

    var shortLabel: String {
        switch self {
        case .unpaired: return "Not paired"
        case .connecting: return "Connecting…"
        case .connected: return "Connected"
        case .reconnecting(let attempt, _): return "PC offline · retry \(attempt)"
        case .kicked: return "Disconnected"
        }
    }
}

struct ToolActivity: Identifiable, Equatable {
    let id = UUID()
    var name: String
    var title: String
    var summary: String
    var ok: Bool?
    var denied: Bool?
    var createdAt = Date()
}

// MARK: - Preferences (non-secret, stored in UserDefaults)

@MainActor
final class Preferences: ObservableObject {
    static let qualityOptions = [40, 55, 70, 80, 90]
    static let resolutionOptions = [640, 960, 1280, 1920]
    static let fpsOptions = [5, 10, 15, 20]

    private let defaults = UserDefaults.standard

    /// -1 means "active display (auto)".
    @Published var defaultMonitor: Int { didSet { defaults.set(defaultMonitor, forKey: "pref.defaultMonitor") } }
    @Published var streamQuality: Int { didSet { defaults.set(streamQuality, forKey: "pref.streamQuality") } }
    @Published var streamResolution: Int { didSet { defaults.set(streamResolution, forKey: "pref.streamResolution") } }
    @Published var streamFPS: Int { didSet { defaults.set(streamFPS, forKey: "pref.streamFPS") } }
    @Published var mouseSensitivity: Double { didSet { defaults.set(mouseSensitivity, forKey: "pref.mouseSensitivity") } }

    // Touch gesture configuration
    @Published var tapToClick: Bool { didSet { defaults.set(tapToClick, forKey: "pref.tapToClick") } }
    @Published var doubleTapDoubleClick: Bool { didSet { defaults.set(doubleTapDoubleClick, forKey: "pref.doubleTapDoubleClick") } }
    @Published var longPressRightClick: Bool { didSet { defaults.set(longPressRightClick, forKey: "pref.longPressRightClick") } }
    @Published var dragToMove: Bool { didSet { defaults.set(dragToMove, forKey: "pref.dragToMove") } }
    @Published var twoFingerScroll: Bool { didSet { defaults.set(twoFingerScroll, forKey: "pref.twoFingerScroll") } }
    @Published var invertScroll: Bool { didSet { defaults.set(invertScroll, forKey: "pref.invertScroll") } }

    // Privacy
    @Published var allowScreenStreaming: Bool { didSet { defaults.set(allowScreenStreaming, forKey: "pref.allowScreenStreaming") } }
    @Published var autoSpeak: Bool { didSet { defaults.set(autoSpeak, forKey: "pref.autoSpeak") } }
    @Published var continuousVoice: Bool { didSet { defaults.set(continuousVoice, forKey: "pref.continuousVoice") } }

    // AI
    @Published var useToolsByDefault: Bool { didSet { defaults.set(useToolsByDefault, forKey: "pref.useToolsByDefault") } }
    @Published var useScreenByDefault: Bool { didSet { defaults.set(useScreenByDefault, forKey: "pref.useScreenByDefault") } }
    @Published var streamingEnabled: Bool { didSet { defaults.set(streamingEnabled, forKey: "pref.streamingEnabled") } }
    @Published var autoSyncConversations: Bool { didSet { defaults.set(autoSyncConversations, forKey: "pref.autoSyncConversations") } }
    @Published var defaultConversationId: String? {
        didSet {
            if let defaultConversationId {
                defaults.set(defaultConversationId, forKey: "pref.defaultConversationId")
            } else {
                defaults.removeObject(forKey: "pref.defaultConversationId")
            }
        }
    }

    // Appearance
    @Published var theme: ThemeChoice { didSet { defaults.set(theme.rawValue, forKey: "pref.theme") } }
    @Published var hapticsEnabled: Bool { didSet { defaults.set(hapticsEnabled, forKey: "pref.hapticsEnabled") } }
    @Published var compactMessages: Bool { didSet { defaults.set(compactMessages, forKey: "pref.compactMessages") } }

    // Notifications
    @Published var notifyTaskFinished: Bool { didSet { defaults.set(notifyTaskFinished, forKey: "pref.notifyTaskFinished") } }
    @Published var notifyApproval: Bool { didSet { defaults.set(notifyApproval, forKey: "pref.notifyApproval") } }
    @Published var notifyDisconnects: Bool { didSet { defaults.set(notifyDisconnects, forKey: "pref.notifyDisconnects") } }
    @Published var notifyFailures: Bool { didSet { defaults.set(notifyFailures, forKey: "pref.notifyFailures") } }

    init() {
        let d = UserDefaults.standard
        func bool(_ key: String, _ fallback: Bool) -> Bool {
            d.object(forKey: key) == nil ? fallback : d.bool(forKey: key)
        }
        func integer(_ key: String, _ fallback: Int) -> Int {
            d.object(forKey: key) == nil ? fallback : d.integer(forKey: key)
        }
        defaultMonitor = integer("pref.defaultMonitor", -1)
        streamQuality = integer("pref.streamQuality", 70)
        streamResolution = integer("pref.streamResolution", 1280)
        streamFPS = integer("pref.streamFPS", 12)
        let storedSensitivity = d.object(forKey: "pref.mouseSensitivity") == nil ? 1.0 : d.double(forKey: "pref.mouseSensitivity")
        mouseSensitivity = min(2.0, max(0.5, storedSensitivity))
        tapToClick = bool("pref.tapToClick", true)
        doubleTapDoubleClick = bool("pref.doubleTapDoubleClick", true)
        longPressRightClick = bool("pref.longPressRightClick", true)
        dragToMove = bool("pref.dragToMove", true)
        twoFingerScroll = bool("pref.twoFingerScroll", true)
        invertScroll = bool("pref.invertScroll", false)
        allowScreenStreaming = bool("pref.allowScreenStreaming", true)
        autoSpeak = bool("pref.autoSpeak", false)
        continuousVoice = bool("pref.continuousVoice", false)
        useToolsByDefault = bool("pref.useToolsByDefault", true)
        useScreenByDefault = bool("pref.useScreenByDefault", false)
        streamingEnabled = bool("pref.streamingEnabled", true)
        autoSyncConversations = bool("pref.autoSyncConversations", true)
        defaultConversationId = d.string(forKey: "pref.defaultConversationId")
        theme = ThemeChoice(rawValue: d.string(forKey: "pref.theme") ?? "") ?? .system
        hapticsEnabled = bool("pref.hapticsEnabled", true)
        compactMessages = bool("pref.compactMessages", false)
        notifyTaskFinished = bool("pref.notifyTaskFinished", true)
        notifyApproval = bool("pref.notifyApproval", true)
        notifyDisconnects = bool("pref.notifyDisconnects", true)
        notifyFailures = bool("pref.notifyFailures", true)
    }

    func streamConfig(monitorOverride: Int? = nil) -> ScreenConfig {
        let monitor: Int?
        if let monitorOverride {
            monitor = monitorOverride >= 0 ? monitorOverride : nil
        } else {
            monitor = defaultMonitor >= 0 ? defaultMonitor : nil
        }
        return ScreenConfig(
            monitor: monitor,
            quality: streamQuality,
            maxWidth: streamResolution,
            fps: streamFPS
        )
    }

    func resolutionLabel(_ width: Int) -> String {
        switch width {
        case 640: return "640 px · Data saver"
        case 960: return "960 px · Balanced"
        case 1280: return "1280 px · Sharp"
        case 1920: return "1920 px · Full HD"
        default: return "\(width) px"
        }
    }
}

// MARK: - App state

@MainActor
final class AppState: ObservableObject {
    @Published var prefs = Preferences()
    let voice = VoiceController()
    let notifications = NotificationService.shared

    // Pairing / connection
    @Published var paired: PairedDesktop?
    @Published var connection: ConnectionState = .unpaired
    @Published var pairingNotice: String?
    @Published var pendingPairLink: PairLink?
    @Published var showPairSheet = false
    @Published var status: StatusResponse?
    @Published var models: ModelsResponse?
    @Published var serverScreenStreams = 0

    // Chat
    @Published var conversations: [Conversation] = []
    @Published var activeConversationId: String?
    @Published var messages: [Message] = []
    @Published var optimisticUserText: String?
    @Published var isLoadingConversations = false
    @Published var isLoadingMessages = false
    @Published var isSending = false
    @Published var isStreaming = false
    @Published var streamingRunId: String?
    @Published var streamingConversationId: String?
    @Published var streamingText = ""
    @Published var thinking = false
    @Published var toolActivity: [ToolActivity] = []
    @Published var pendingApproval: ApprovalPayload?
    @Published var plan: PlanUpdatePayload?
    @Published var isCancelling = false
    @Published var notice: String?
    @Published var errorMessage: String?

    // Activity
    @Published var activityActions: [ActionRecord] = []
    @Published var activeRuns: [ActiveRun] = []
    @Published var isRefreshingActivity = false

    // Navigation / lifecycle
    @Published var selectedTab: AppTab = .chat
    @Published var scenePhase: ScenePhase = .active
    @Published var showVoicePanel = false
    @Published var notificationPermissionAsked = false

    private var client: APIClient?
    private var eventSocket: EventSocket?
    private var reconnectTask: Task<Void, Never>?
    private var reconnectAttempt = 0
    private var isConnecting = false
    private var outageActive = false
    private var hadConnectedOnce = false
    private var cancellables = Set<AnyCancellable>()

    var api: APIClient? { client }
    var isConnected: Bool { connection.isConnected }
    var activeConversation: Conversation? { conversations.first { $0.id == activeConversationId } }
    var isStreamingActive: Bool { isStreaming && streamingConversationId == activeConversationId }

    init() {
        prefs.objectWillChange
            .sink { [weak self] _ in self?.objectWillChange.send() }
            .store(in: &cancellables)
        voice.objectWillChange
            .sink { [weak self] _ in self?.objectWillChange.send() }
            .store(in: &cancellables)

        voice.onFinalTranscript = { [weak self] text in
            guard let self else { return }
            Task { @MainActor in
                await self.send(text: text, useTools: self.prefs.useToolsByDefault, useScreen: self.prefs.useScreenByDefault)
            }
        }

        if let saved = KeychainStore.load() {
            paired = saved
            connection = .connecting
        } else {
            paired = nil
            connection = .unpaired
        }
    }

    // MARK: - Lifecycle

    func bootstrap() async {
        guard let desktop = paired else {
            connection = .unpaired
            return
        }
        if isConnected || isConnecting { return }
        setupClient(for: desktop)
        await performConnect(manual: false)
    }

    func setScenePhase(_ phase: ScenePhase) {
        scenePhase = phase
        guard phase == .active else { return }
        if let desktop = paired {
            if case .unpaired = connection {
                setupClient(for: desktop)
            }
            if !isConnected && !isConnecting {
                if case .kicked = connection {
                    // A "Disconnect all" from the PC stays disconnected until the
                    // user taps Reconnect.
                } else {
                    reconnectTask?.cancel()
                    Task { await performConnect(manual: false) }
                }
            } else if isConnected {
                Task {
                    await refreshStatus(silent: true)
                    if prefs.autoSyncConversations {
                        await refreshConversations(silent: true)
                        await refreshMessages(silent: true)
                    }
                    if selectedTab == .activity { await refreshActivity() }
                }
            }
        }
    }

    private func setupClient(for desktop: PairedDesktop) {
        if client == nil {
            let newClient = APIClient(desktop: desktop)
            newClient.onUnauthorized = { [weak self] in
                Task { @MainActor [weak self] in self?.handleUnauthorized() }
            }
            client = newClient
        }
    }

    // MARK: - Connect / reconnect

    func reconnect() {
        guard let desktop = paired else { return }
        reconnectTask?.cancel()
        reconnectTask = nil
        reconnectAttempt = 0
        setupClient(for: desktop)
        connection = .connecting
        Task { await performConnect(manual: true) }
    }

    private func performConnect(manual: Bool) async {
        guard let desktop = paired, let api = client else { return }
        if isConnecting { return }
        isConnecting = true
        defer { isConnecting = false }

        if manual {
            connection = .connecting
        }

        do {
            _ = try await APIClient.ping(host: desktop.host, port: desktop.port)
            let freshStatus = try await api.status()
            let freshModels = try? await api.models()
            let freshConversations = (try? await api.conversations()) ?? conversations

            status = freshStatus
            if let freshModels { models = freshModels }
            serverScreenStreams = freshStatus.server.screenStreams
            conversations = freshConversations

            let wasOutage = outageActive
            outageActive = false
            reconnectAttempt = 0
            connection = .connected

            if hadConnectedOnce && wasOutage {
                notifyConnection(title: "\(desktop.desktopName) reconnected", body: "Sollstice Mobile is connected to your PC again.")
            }
            hadConnectedOnce = true

            if !notificationPermissionAsked {
                notificationPermissionAsked = true
                notifications.requestAuthorization()
            }
            notifications.clear(id: "connection")

            if activeConversationId == nil || !conversations.contains(where: { $0.id == activeConversationId }) {
                if let preferred = prefs.defaultConversationId, conversations.contains(where: { $0.id == preferred }) {
                    await openConversation(preferred, force: true)
                } else if let latest = conversations.first {
                    await openConversation(latest.id, force: true)
                } else {
                    activeConversationId = nil
                    messages = []
                }
            } else {
                await refreshMessages(silent: true)
            }

            startEventSocket()
        } catch let error as APIError where error.isUnauthorized {
            outageActive = false
            handleUnauthorized()
        } catch {
            reconnectAttempt += 1
            let attempt = reconnectAttempt
            let message = (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
            connection = .reconnecting(attempt: attempt, reason: message)
            if !outageActive {
                outageActive = true
                notifyConnection(title: "\(desktop.desktopName) disconnected", body: message)
            }
            scheduleReconnect(attempt: attempt + 1)
        }
    }

    private func scheduleReconnect(attempt: Int) {
        reconnectTask?.cancel()
        let delay = min(15.0, 0.8 * pow(1.8, Double(min(attempt, 6))))
        reconnectTask = Task { [weak self] in
            let nanos = UInt64(delay * 1_000_000_000)
            try? await Task.sleep(nanoseconds: nanos)
            guard !Task.isCancelled, let self else { return }
            if self.scenePhase == .active && self.paired != nil {
                await self.performConnect(manual: false)
            } else {
                self.scheduleReconnect(attempt: attempt + 1)
            }
        }
    }

    private func startEventSocket() {
        stopEventSocket()
        guard let desktop = paired else { return }
        let socket = EventSocket(desktop: desktop)
        socket.onEvent = { [weak self] envelope in
            self?.handleEvent(envelope)
        }
        socket.onStateChange = { [weak self] state in
            self?.handleSocketState(state)
        }
        eventSocket = socket
        socket.connect()
    }

    private func stopEventSocket() {
        eventSocket?.disconnect()
        eventSocket = nil
    }

    private func handleSocketState(_ state: EventSocket.State) {
        switch state {
        case .connecting:
            break
        case .connected:
            if !isConnected && paired != nil {
                connection = .connected
            }
        case .kicked:
            stopEventSocket()
            connection = .kicked("Disconnected by \(paired?.desktopName ?? "your PC"). Reconnect when you are ready, or pair again on the PC.")
            resetStreamingState()
            notifyConnection(title: "Disconnected from \(paired?.desktopName ?? "your PC")", body: "Mobile Access was disconnected on the PC. Open Sollstice to reconnect.")
        case .disconnected(let reason):
            guard paired != nil else { return }
            if case .kicked = connection { return }
            reconnectAttempt = max(reconnectAttempt, 1)
            connection = .reconnecting(attempt: reconnectAttempt, reason: reason)
            if !outageActive {
                outageActive = true
                notifyConnection(title: "\(paired?.desktopName ?? "PC") disconnected", body: reason)
            }
            scheduleReconnect(attempt: reconnectAttempt + 1)
        }
    }

    private func notifyConnection(title: String, body: String) {
        guard prefs.notifyDisconnects, scenePhase != .active else { return }
        notifications.notify(title: title, body: body, id: "connection")
    }

    private func handleUnauthorized() {
        let name = paired?.desktopName ?? "your PC"
        clearSession(message: "This iPhone is no longer authorised on \(name). The device was revoked on the PC, or Mobile Access was turned off. Open Sollstice Desktop → Settings → Mobile Access, generate a new pairing QR code and pair again.")
    }

    private func clearSession(message: String?) {
        reconnectTask?.cancel()
        reconnectTask = nil
        stopEventSocket()
        isConnecting = false
        outageActive = false
        hadConnectedOnce = false
        reconnectAttempt = 0
        KeychainStore.delete()
        paired = nil
        client = nil
        pairingNotice = message
        status = nil
        models = nil
        conversations = []
        activeConversationId = nil
        messages = []
        optimisticUserText = nil
        activityActions = []
        activeRuns = []
        serverScreenStreams = 0
        resetStreamingState()
        connection = .unpaired
        voice.stopSpeaking()
        voice.stopListening(cancelled: true)
        notifications.clear(id: "connection")
    }

    func unpair() {
        clearSession(message: nil)
    }

    func handleDeepLink(_ url: URL) {
        guard let link = PairLink(url: url) else { return }
        pendingPairLink = link
        if paired != nil {
            showPairSheet = true
        }
    }

    // MARK: - Pairing

    /// Pings the PC, redeems the one-time code and stores the new device token
    /// in the Keychain. Throws a user-facing error when pairing fails.
    func pair(host: String, port: Int, code: String, deviceName: String) async throws {
        let cleanHost = host.trimmingCharacters(in: .whitespacesAndNewlines)
        let digits = code.filter { $0.isNumber }
        guard !cleanHost.isEmpty else { throw APIError.server(status: 400, message: "Enter the PC address shown under the QR code.") }
        guard (1...65535).contains(port) else { throw APIError.server(status: 400, message: "The port must be between 1 and 65535.") }
        guard digits.count == 8 else { throw APIError.server(status: 400, message: "The pairing code has 8 digits.") }
        let name = deviceName.trimmingCharacters(in: .whitespacesAndNewlines)

        _ = try await APIClient.ping(host: cleanHost, port: port)
        let result = try await APIClient.pair(
            host: cleanHost,
            port: port,
            code: digits,
            deviceName: name.isEmpty ? "iPhone" : name
        )
        let desktop = PairedDesktop(
            deviceId: result.deviceId,
            token: result.token,
            host: cleanHost,
            port: port,
            desktopName: result.desktopName,
            deviceName: result.deviceName,
            pairedAt: Date()
        )
        guard KeychainStore.save(desktop) else {
            throw APIError.transport("Could not save the pairing securely in the iOS Keychain.")
        }

        reconnectTask?.cancel()
        reconnectTask = nil
        stopEventSocket()
        client = nil
        paired = desktop
        pairingNotice = nil
        pendingPairLink = nil
        status = nil
        models = nil
        conversations = []
        activeConversationId = nil
        messages = []
        resetStreamingState()
        connection = .connecting
        outageActive = false
        hadConnectedOnce = false
        reconnectAttempt = 0
        setupClient(for: desktop)
        await performConnect(manual: true)
    }

    // MARK: - Refreshing data

    func refreshStatus(silent: Bool = false) async {
        guard let api = client else { return }
        do {
            let fresh = try await api.status()
            status = fresh
            serverScreenStreams = fresh.server.screenStreams
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            if !silent { errorMessage = error.localizedDescription }
        }
    }

    func refreshModels() async {
        guard let api = client else { return }
        do {
            models = try await api.models()
            await refreshStatus(silent: true)
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func refreshConversations(silent: Bool = false) async {
        guard let api = client else { return }
        if !silent { isLoadingConversations = true }
        defer { if !silent { isLoadingConversations = false } }
        do {
            let fresh = try await api.conversations()
            conversations = fresh
            if let active = activeConversationId, !fresh.contains(where: { $0.id == active }) {
                if isStreaming && streamingConversationId == active { return }
                activeConversationId = nil
                messages = []
                if let next = fresh.first {
                    await openConversation(next.id, force: true)
                }
            } else if activeConversationId == nil, !isStreaming, let first = fresh.first {
                await openConversation(first.id, force: true)
            }
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            if !silent { errorMessage = error.localizedDescription }
        }
    }

    func refreshMessages(silent: Bool = false) async {
        guard let api = client, let id = activeConversationId else { return }
        if !silent { isLoadingMessages = true }
        defer { if !silent { isLoadingMessages = false } }
        do {
            let response = try await api.messages(conversationId: id)
            guard activeConversationId == id else { return }
            messages = response.messages
            if let idx = conversations.firstIndex(where: { $0.id == id }) {
                conversations[idx] = response.conversation
            }
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            if !silent { errorMessage = error.localizedDescription }
        }
    }

    func refreshActivity() async {
        guard let api = client else { return }
        isRefreshingActivity = true
        defer { isRefreshingActivity = false }
        do {
            let response = try await api.activity(limit: 60)
            activityActions = response.actions
            activeRuns = response.activeRuns
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            if isConnected { errorMessage = error.localizedDescription }
        }
    }

    // MARK: - Conversations

    func openConversation(_ id: String, force: Bool = false) async {
        if !force && activeConversationId == id { return }
        activeConversationId = id
        isLoadingMessages = true
        defer {
            if activeConversationId == id { isLoadingMessages = false }
        }
        do {
            if let api = client {
                let response = try await api.messages(conversationId: id)
                guard activeConversationId == id else { return }
                messages = response.messages
                if let idx = conversations.firstIndex(where: { $0.id == id }) {
                    conversations[idx] = response.conversation
                }
            }
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            if activeConversationId == id {
                errorMessage = error.localizedDescription
            }
        }
    }

    func startNewConversation() async {
        guard let api = client, isConnected else {
            selectedTab = .chat
            _ = await createConversationIfNeeded()
            return
        }
        guard !isStreaming else {
            notice = "Stop the running reply before starting another chat."
            selectedTab = .chat
            return
        }
        do {
            let created = try await api.createConversation()
            conversations.removeAll { $0.id == created.id }
            conversations.insert(created, at: 0)
            activeConversationId = created.id
            messages = []
            optimisticUserText = nil
            selectedTab = .chat
            Haptics.selection(prefs.hapticsEnabled)
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func createConversationIfNeeded() async -> String? {
        guard let api = client else { return nil }
        if let existing = activeConversationId { return existing }
        do {
            let created = try await api.createConversation()
            conversations.removeAll { $0.id == created.id }
            conversations.insert(created, at: 0)
            activeConversationId = created.id
            messages = []
            return created.id
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
            return nil
        } catch {
            errorMessage = error.localizedDescription
            return nil
        }
    }

    func renameConversation(id: String, title: String) async {
        guard let api = client else { return }
        do {
            let updated = try await api.renameConversation(id: id, title: title)
            if let idx = conversations.firstIndex(where: { $0.id == id }) {
                conversations[idx] = updated
            }
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func deleteConversation(id: String) async {
        guard let api = client else { return }
        if isStreaming && streamingConversationId == id {
            notice = "Stop the running reply before deleting this conversation."
            return
        }
        do {
            try await api.deleteConversation(id: id)
            conversations.removeAll { $0.id == id }
            if prefs.defaultConversationId == id { prefs.defaultConversationId = nil }
            if activeConversationId == id {
                activeConversationId = nil
                messages = []
                if let next = conversations.first {
                    await openConversation(next.id, force: true)
                }
            }
            Haptics.success(prefs.hapticsEnabled)
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func setDefaultConversation(_ id: String?) {
        prefs.defaultConversationId = id
        notice = id == nil ? "Default conversation cleared." : "This conversation opens first on launch."
    }

    // MARK: - Sending chat

    func send(text: String, useTools: Bool, useScreen: Bool) async {
        let content = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !content.isEmpty else { return }
        guard isConnected, let api = client else {
            errorMessage = "Not connected to your PC. Reconnect from the banner above."
            Haptics.error(prefs.hapticsEnabled)
            return
        }
        guard !isStreaming && !isSending else {
            notice = "A reply is already running. Stop it or wait for it to finish."
            return
        }
        guard let conversationId = await createConversationIfNeeded() else { return }

        optimisticUserText = content
        beginRun(conversationId: conversationId)
        Haptics.tap(prefs.hapticsEnabled)

        do {
            let response = try await api.chat(
                conversationId: conversationId,
                content: content,
                useTools: useTools,
                useScreen: useScreen
            )
            if activeConversationId == response.conversationId, isStreaming, streamingConversationId == response.conversationId, streamingRunId == nil {
                streamingRunId = response.runId
            }
            if activeConversationId == conversationId {
                optimisticUserText = nil
                await refreshMessages(silent: true)
            }
            await refreshConversations(silent: true)
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            failRun(conversationId: conversationId, message: error.localizedDescription)
        }
    }

    func regenerate(useTools: Bool) async {
        guard let api = client, isConnected, let conversationId = activeConversationId else { return }
        guard !isStreaming && !isSending else {
            notice = "A reply is already running. Stop it or wait for it to finish."
            return
        }
        beginRun(conversationId: conversationId)
        Haptics.tap(prefs.hapticsEnabled)
        do {
            let response = try await api.regenerate(conversationId: conversationId, useTools: useTools)
            if activeConversationId == response.conversationId, isStreaming, streamingRunId == nil {
                streamingRunId = response.runId
            }
            if activeConversationId == conversationId {
                await refreshMessages(silent: true)
            }
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            failRun(conversationId: conversationId, message: error.localizedDescription)
        }
    }

    func editAndResend(messageId: String, newText: String, useTools: Bool) async {
        let content = newText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !content.isEmpty, let api = client, isConnected, let conversationId = activeConversationId else { return }
        guard !isStreaming && !isSending else {
            notice = "A reply is already running. Stop it or wait for it to finish."
            return
        }
        beginRun(conversationId: conversationId)
        optimisticUserText = content
        Haptics.tap(prefs.hapticsEnabled)
        do {
            let response = try await api.editMessage(conversationId: conversationId, messageId: messageId, content: content, useTools: useTools)
            if activeConversationId == response.conversationId, isStreaming, streamingRunId == nil {
                streamingRunId = response.runId
            }
            if activeConversationId == conversationId {
                optimisticUserText = nil
                await refreshMessages(silent: true)
            }
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            failRun(conversationId: conversationId, message: error.localizedDescription)
        }
    }

    private func beginRun(conversationId: String) {
        isSending = true
        isStreaming = true
        isCancelling = false
        streamingRunId = nil
        streamingConversationId = conversationId
        streamingText = ""
        thinking = true
        toolActivity = []
        pendingApproval = nil
        plan = nil
        notice = nil
        errorMessage = nil
        if voice.isSpeaking { voice.stopSpeaking() }
    }

    private func failRun(conversationId: String, message: String) {
        if streamingConversationId == conversationId {
            resetStreamingState()
        }
        optimisticUserText = nil
        errorMessage = message
        Haptics.error(prefs.hapticsEnabled)
    }

    private func resetStreamingState() {
        isSending = false
        isStreaming = false
        isCancelling = false
        streamingRunId = nil
        streamingConversationId = nil
        streamingText = ""
        optimisticUserText = nil
        thinking = false
        toolActivity = []
        pendingApproval = nil
    }

    func stopGeneration() {
        guard let runId = streamingRunId, let api = client else {
            if isSending { notice = "Still starting the reply…" }
            return
        }
        guard !isCancelling else { return }
        isCancelling = true
        Haptics.tap(prefs.hapticsEnabled)
        Task {
            do {
                try await api.cancel(runId: runId)
                notice = "Stopping the reply…"
            } catch let error as APIError where error.isUnauthorized {
                handleUnauthorized()
            } catch {
                isCancelling = false
                if let status = (error as? APIError)?.statusCode, status == 404 {
                    notice = "The reply already finished."
                } else {
                    errorMessage = error.localizedDescription
                }
            }
        }
    }

    func cancelRun(_ runId: String) async {
        guard let api = client else { return }
        do {
            try await api.cancel(runId: runId)
            notice = "Task stopped."
            Haptics.success(prefs.hapticsEnabled)
            await refreshActivity()
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            errorMessage = error.localizedDescription
            await refreshActivity()
        }
    }

    func resolveApproval(approved: Bool) {
        guard let approval = pendingApproval, let api = client else { return }
        pendingApproval = nil
        if approved { Haptics.success(prefs.hapticsEnabled) } else { Haptics.warning(prefs.hapticsEnabled) }
        Task {
            do {
                try await api.resolveApproval(requestId: approval.requestId, approved: approved)
                notice = approved ? "Approved on iPhone. Sollstice continues." : "Denied. Sollstice will not run that action."
            } catch let error as APIError where error.isUnauthorized {
                handleUnauthorized()
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }

    func switchModel(_ name: String) async {
        guard let api = client else { return }
        do {
            let result = try await api.setModel(name)
            if let fresh = try? await api.models() {
                models = fresh
            }
            await refreshStatus(silent: true)
            notice = "\(result.selected) is now the model on your PC."
            Haptics.success(prefs.hapticsEnabled)
        } catch let error as APIError where error.isUnauthorized {
            handleUnauthorized()
        } catch {
            errorMessage = error.localizedDescription
            Haptics.error(prefs.hapticsEnabled)
        }
    }

    // MARK: - Voice

    func startVoice() {
        voice.continuousMode = prefs.continuousVoice
        voice.startListening()
    }

    func stopVoiceAndSend() {
        voice.stopListening(cancelled: false)
    }

    func cancelVoice() {
        voice.stopListening(cancelled: true)
    }

    func toggleSpeak(_ text: String) {
        if voice.isSpeaking {
            voice.stopSpeaking()
        } else {
            voice.continuousMode = false
            voice.speak(text)
        }
    }

    // MARK: - Events

    private func handleEvent(_ envelope: EventEnvelope) {
        let payload = envelope.payload
        switch envelope.event {
        case "mobile:hello":
            if let hello = payload.decode(HelloPayload.self) {
                if let current = status?.desktop.name, current != hello.desktop {
                    Task { await refreshStatus(silent: true); await refreshModels() }
                }
            }

        case "chat:delta":
            guard let delta = payload.decode(DeltaPayload.self) else { return }
            guard delta.conversationId == activeConversationId else { return }
            if streamingRunId == nil, isStreaming {
                streamingRunId = delta.runId
                streamingConversationId = delta.conversationId
            }
            guard delta.runId == nil || streamingRunId == delta.runId else { return }
            thinking = false
            if prefs.streamingEnabled {
                streamingText += delta.delta
            }

        case "chat:thinking":
            guard let ref = payload.decode(RunRefPayload.self), ref.conversationId == activeConversationId else { return }
            if streamingRunId == nil, isStreaming {
                streamingRunId = ref.runId
            }
            thinking = true

        case "chat:tool_start":
            let tool = payload.decode(ToolEventPayload.self)
            guard tool?.conversationId == nil || tool?.conversationId == activeConversationId else { return }
            let name = tool?.name ?? "tool"
            thinking = false
            toolActivity.append(
                ToolActivity(
                    name: name,
                    title: tool?.title ?? Self.prettyToolName(name),
                    summary: tool?.summary ?? ""
                )
            )

        case "chat:tool_result":
            let tool = payload.decode(ToolEventPayload.self)
            guard tool?.conversationId == nil || tool?.conversationId == activeConversationId else { return }
            let name = tool?.name ?? "tool"
            if let idx = toolActivity.lastIndex(where: { $0.name == name && $0.ok == nil }) {
                toolActivity[idx].ok = tool?.ok
                toolActivity[idx].denied = tool?.denied
                if let summary = tool?.summary, !summary.isEmpty {
                    toolActivity[idx].summary = summary
                }
            } else {
                toolActivity.append(
                    ToolActivity(
                        name: name,
                        title: Self.prettyToolName(name),
                        summary: tool?.summary ?? "",
                        ok: tool?.ok,
                        denied: tool?.denied
                    )
                )
            }

        case "chat:approval":
            if let approval = payload.decode(ApprovalPayload.self) {
                pendingApproval = approval
                thinking = false
                Haptics.warning(prefs.hapticsEnabled)
                if prefs.notifyApproval && (scenePhase != .active || selectedTab != .chat || approval.conversationId != activeConversationId) {
                    notifications.notify(
                        title: "Sollstice needs confirmation",
                        body: approval.title.isEmpty ? approval.summary : approval.title,
                        id: "approval-\(approval.requestId)"
                    )
                }
            }

        case "chat:approval_resolved":
            if let requestId = payload["request_id"]?.stringValue {
                if pendingApproval?.requestId == requestId {
                    pendingApproval = nil
                    notifications.clear(id: "approval-\(requestId)")
                }
            } else if pendingApproval != nil {
                pendingApproval = nil
            }

        case "task:update":
            guard let update = payload.decode(PlanUpdatePayload.self) else { return }
            if update.conversationId == nil || update.conversationId == activeConversationId {
                plan = update
            }

        case "chat:notice":
            guard let note = payload.decode(NoticePayload.self) else { return }
            if note.conversationId == nil || note.conversationId == activeConversationId {
                notice = note.text
            }

        case "chat:done":
            handleDone(payload)

        case "conversations:changed", "chat:turn_saved":
            guard prefs.autoSyncConversations else { return }
            Task {
                await refreshConversations(silent: true)
                if envelope.event == "chat:turn_saved", !isStreaming,
                   let cid = payload["conversation_id"]?.stringValue, cid == activeConversationId {
                    await refreshMessages(silent: true)
                }
            }

        case "mobile:manual_control":
            if let manual = payload.decode(ManualControlPayload.self), (manual.cancelledRuns ?? 0) > 0 {
                if isStreaming {
                    resetStreamingState()
                    notice = "\(manual.by ?? "Your iPhone") took manual control and stopped the running AI task."
                    Task { await refreshMessages(silent: true) }
                }
            }

        case "mobile:resync":
            Task {
                await refreshStatus(silent: true)
                await refreshConversations(silent: true)
                if !isStreaming { await refreshMessages(silent: true) }
                if selectedTab == .activity { await refreshActivity() }
            }

        case "computer:action":
            if selectedTab == .activity {
                Task { await refreshActivity() }
            }

        default:
            break
        }
    }

    private func handleDone(_ payload: JSONValue) {
        let done = payload.decode(DonePayload.self)
        let conversationChanged: String? = done?.conversationId
        let matchesCurrentRun = done?.runId != nil && done?.runId == streamingRunId
        let matchesCurrentConversation = conversationChanged != nil && conversationChanged == streamingConversationId && isStreaming
        let wasStreaming = isStreaming

        if wasStreaming && (matchesCurrentRun || matchesCurrentConversation) {
            thinking = false
            isStreaming = false
            isSending = false
            isCancelling = false
            streamingRunId = nil
            pendingApproval = nil
            if let error = done?.error, !error.isEmpty {
                errorMessage = error
                if prefs.notifyFailures, scenePhase != .active {
                    notifications.notify(title: "Sollstice task failed", body: error, id: "task-failed")
                }
                Haptics.error(prefs.hapticsEnabled)
            } else if done?.stopped == true {
                notice = "Stopped."
            } else {
                Haptics.success(prefs.hapticsEnabled)
                if prefs.notifyTaskFinished, scenePhase != .active {
                    let preview = self.streamingText.isEmpty ? "A response is ready." : String(self.streamingText.prefix(140))
                    notifications.notify(title: "Sollstice finished", body: preview, id: "task-finished")
                }
            }
            let cid = streamingConversationId
            streamingText = ""
            streamingConversationId = nil
            toolActivity = []
            optimisticUserText = nil
            Task {
                if self.activeConversationId == cid {
                    await self.refreshMessages(silent: true)
                    await self.maybeSpeakLatestReply()
                }
                await self.refreshConversations(silent: true)
            }
        } else if let cid = conversationChanged {
            Task {
                await refreshConversations(silent: true)
                if cid == activeConversationId, !isStreaming {
                    await refreshMessages(silent: true)
                }
            }
        } else {
            Task { await refreshConversations(silent: true) }
        }
    }

    private func maybeSpeakLatestReply() async {
        guard prefs.autoSpeak || voice.continuousMode else { return }
        guard let last = messages.last(where: { $0.isAssistant && !$0.content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }) else { return }
        voice.continuousMode = prefs.continuousVoice
        voice.speak(last.content, allowResume: true)
    }

    static func prettyToolName(_ raw: String) -> String {
        let cleaned = raw.replacingOccurrences(of: "_", with: " ").replacingOccurrences(of: "-", with: " ")
        if cleaned.isEmpty { return raw }
        return cleaned.prefix(1).uppercased() + cleaned.dropFirst()
    }
}
