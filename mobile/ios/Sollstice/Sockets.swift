import Foundation

// MARK: - Event WebSocket

/// Long-lived authenticated event socket (`/api/events`).
/// AppState owns reconnection policy; this class reports clean disconnects and
/// server-pushed kicks separately so a "Disconnect all" is not undone by an
/// instant auto-reconnect.
@MainActor
final class EventSocket {
    enum State {
        case connecting
        case connected
        case disconnected(reason: String)
        case kicked
    }

    private let desktop: PairedDesktop
    private let session: URLSession
    private var task: URLSessionWebSocketTask?
    private var receiveLoop: Task<Void, Never>?
    private var keepaliveLoop: Task<Void, Never>?
    private var isRunning = false
    private var receivedHello = false
    private var kicked = false

    var onEvent: (@MainActor (EventEnvelope) -> Void)?
    var onStateChange: (@MainActor (State) -> Void)?

    init(desktop: PairedDesktop) {
        self.desktop = desktop
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 30
        config.waitsForConnectivity = false
        self.session = URLSession(configuration: config)
    }

    var socketURL: URL? {
        URL(string: "ws://\(desktop.host):\(desktop.port)/api/events")
    }

    func connect() {
        guard !isRunning else { return }
        guard let url = socketURL else {
            onStateChange?(.disconnected(reason: "The desktop address is not valid."))
            return
        }
        isRunning = true
        receivedHello = false
        kicked = false
        onStateChange?(.connecting)
        var request = URLRequest(url: url)
        request.setValue("Bearer \(desktop.token)", forHTTPHeaderField: "Authorization")
        let socket = session.webSocketTask(with: request)
        task = socket
        socket.resume()
        startReceiveLoop(socket)
        startKeepalive()
    }

    func disconnect() {
        isRunning = false
        receiveLoop?.cancel()
        receiveLoop = nil
        keepaliveLoop?.cancel()
        keepaliveLoop = nil
        task?.cancel(with: .normalClosure, reason: nil)
        task = nil
    }

    private func startReceiveLoop(_ socket: URLSessionWebSocketTask) {
        receiveLoop?.cancel()
        receiveLoop = Task { [weak self] in
            while !Task.isCancelled {
                guard let self, self.isRunning, self.task === socket else { break }
                do {
                    let message = try await socket.receive()
                    guard self.task === socket else { break }
                    switch message {
                    case .string(let text):
                        self.handleText(text)
                    case .data(let data):
                        if let text = String(data: data, encoding: .utf8) { self.handleText(text) }
                    @unknown default:
                        break
                    }
                } catch {
                    if Task.isCancelled { break }
                    self?.handleSocketEnded(socket, error: error)
                    break
                }
            }
        }
    }

    private func startKeepalive() {
        keepaliveLoop?.cancel()
        keepaliveLoop = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 20_000_000_000)
                guard let self, self.isRunning, let socket = self.task else { break }
                socket.send(.string("ping")) { _ in }
            }
        }
    }

    private func handleText(_ text: String) {
        guard let data = text.data(using: .utf8),
              let envelope = try? JSONDecoder().decode(EventEnvelope.self, from: data) else { return }
        if envelope.event == "mobile:hello" {
            receivedHello = true
            onStateChange?(.connected)
        } else if envelope.event == "mobile:disconnected" {
            kicked = true
            onEvent?(envelope)
            let socket = task
            disconnect()
            socket?.cancel(with: .normalClosure, reason: nil)
            onStateChange?(.kicked)
            return
        }
        onEvent?(envelope)
    }

    private func handleSocketEnded(_ socket: URLSessionWebSocketTask, error: Error) {
        guard task === socket else { return }
        let wasKicked = kicked
        let hadHello = receivedHello
        let wasRunning = isRunning
        task = nil
        receiveLoop = nil
        keepaliveLoop?.cancel()
        keepaliveLoop = nil
        isRunning = false
        if wasKicked || !wasRunning { return }
        let reason: String
        if let urlError = error as? URLError {
            switch urlError.code {
            case .notConnectedToInternet: reason = "No internet connection."
            case .cannotConnectToHost, .cannotFindHost: reason = "The PC is offline or Mobile Access is off."
            case .timedOut: reason = "The PC did not answer."
            default: reason = hadHello ? "The connection to the PC was interrupted." : "Could not reach the PC."
            }
        } else {
            reason = hadHello ? "The connection to the PC was interrupted." : "Could not reach the PC."
        }
        onStateChange?(.disconnected(reason: reason))
    }
}

// MARK: - Screen stream configuration

struct ScreenConfig: Equatable {
    var monitor: Int?
    var quality: Int
    var maxWidth: Int
    var fps: Int

    func payload(type: String) -> [String: Any] {
        var body: [String: Any] = [
            "type": type,
            "quality": min(95, max(20, quality)),
            "max_width": maxWidth,
            "fps": max(1, fps)
        ]
        if let monitor { body["monitor"] = monitor }
        return body
    }
}

// MARK: - Live screen stream WebSocket

/// Receives live JPEG frames from `GET /api/screen` (WebSocket).
/// Frames exist only in memory; nothing is written to disk or Photos.
@MainActor
final class ScreenStreamClient {
    enum State: Equatable {
        case idle
        case connecting
        case streaming
        case reconnecting(attempt: Int)
        case blocked(String)
        case error(String)
        case stopped
    }

    private let desktop: PairedDesktop
    private let session: URLSession
    private var task: URLSessionWebSocketTask?
    private var receiveLoop: Task<Void, Never>?
    private var reconnectTask: Task<Void, Never>?
    private var running = false
    private var generation = 0
    private var attempt = 0
    private var pendingMeta: ScreenFrameMeta?
    private var config = ScreenConfig(monitor: nil, quality: 70, maxWidth: 1280, fps: 12)

    var onFrame: (@MainActor (Data, ScreenFrameMeta) -> Void)?
    var onStateChange: (@MainActor (State) -> Void)?

    init(desktop: PairedDesktop) {
        self.desktop = desktop
        let sessionConfig = URLSessionConfiguration.ephemeral
        sessionConfig.timeoutIntervalForRequest = 30
        sessionConfig.waitsForConnectivity = false
        self.session = URLSession(configuration: sessionConfig)
    }

    private var socketURL: URL? {
        URL(string: "ws://\(desktop.host):\(desktop.port)/api/screen")
    }

    func start(config: ScreenConfig) {
        self.config = config
        running = true
        attempt = 0
        pendingMeta = nil
        reconnectTask?.cancel()
        reconnectTask = nil
        openSocket()
    }

    func update(config: ScreenConfig) {
        let changed = self.config != config
        self.config = config
        guard changed, running else { return }
        send(config.payload(type: "config"))
    }

    func stop() {
        running = false
        generation += 1
        reconnectTask?.cancel()
        reconnectTask = nil
        receiveLoop?.cancel()
        receiveLoop = nil
        let socket = task
        task = nil
        if let socket {
            socket.send(.string("{\"type\":\"stop\"}")) { _ in }
            socket.cancel(with: .normalClosure, reason: nil)
        }
        pendingMeta = nil
        emit(.stopped)
    }

    private func emit(_ state: State) {
        onStateChange?(state)
    }

    private func openSocket() {
        guard running else { return }
        guard let url = socketURL else {
            emit(.error("The desktop address is not valid."))
            return
        }
        generation += 1
        let gen = generation
        pendingMeta = nil
        emit(attempt == 0 ? .connecting : .reconnecting(attempt: attempt))
        var request = URLRequest(url: url)
        request.setValue("Bearer \(desktop.token)", forHTTPHeaderField: "Authorization")
        let socket = session.webSocketTask(with: request)
        task = socket
        socket.resume()
        // The server sends `ready` first; sending start now is safe because the
        // server reads commands after the handshake and answers with `started`.
        send(config.payload(type: "start"))

        receiveLoop?.cancel()
        receiveLoop = Task { [weak self] in
            while !Task.isCancelled {
                guard let self, self.running, self.generation == gen, self.task === socket else { break }
                do {
                    let message = try await socket.receive()
                    guard self.generation == gen, self.task === socket else { break }
                    switch message {
                    case .string(let text):
                        self.handleText(text, generation: gen)
                    case .data(let data):
                        if let meta = self.pendingMeta {
                            self.pendingMeta = nil
                            self.attempt = 0
                            self.onFrame?(data, meta)
                        }
                    @unknown default:
                        break
                    }
                } catch {
                    if Task.isCancelled { break }
                    self.handleSocketClosed(socket, generation: gen, error: error)
                    break
                }
            }
        }
    }

    private func send(_ body: [String: Any]) {
        guard let socket = task,
              let data = try? JSONSerialization.data(withJSONObject: body),
              let text = String(data: data, encoding: .utf8) else { return }
        socket.send(.string(text)) { _ in }
    }

    private func handleText(_ text: String, generation gen: Int) {
        guard let data = text.data(using: .utf8),
              let meta = try? JSONDecoder().decode(ScreenMeta.self, from: data) else { return }
        switch meta.type {
        case "frame":
            if let frameMeta = meta.frame {
                pendingMeta = frameMeta
            }
        case "ready":
            // Re-announce the desired configuration for a fresh socket.
            break
        case "started", "config":
            if let fps = meta.fps { _ = fps }
        case "blocked":
            emit(.blocked(meta.reason ?? "The PC is showing a Windows security screen. Streaming pauses until it closes."))
        case "error":
            emit(.error(meta.message ?? "The PC could not capture the screen."))
        case "stopped":
            break
        default:
            break
        }
    }

    private func handleSocketClosed(_ socket: URLSessionWebSocketTask, generation gen: Int, error: Error) {
        guard running, generation == gen, task === socket else { return }
        task = nil
        pendingMeta = nil
        scheduleReconnect()
    }

    private func scheduleReconnect() {
        guard running else { return }
        reconnectTask?.cancel()
        attempt += 1
        let current = attempt
        let delaySeconds = min(8.0, 0.5 * pow(2.0, Double(min(current, 5))))
        emit(.reconnecting(attempt: current))
        let gen = generation
        reconnectTask = Task { [weak self] in
            let nanos = UInt64(delaySeconds * 1_000_000_000)
            try? await Task.sleep(nanoseconds: nanos)
            guard !Task.isCancelled, let self, self.running, self.generation == gen else { return }
            self.openSocket()
        }
    }
}

// MARK: - Frame rate / state convenience

extension ScreenStreamClient.State {
    var label: String {
        switch self {
        case .idle: return "Idle"
        case .connecting: return "Connecting…"
        case .streaming: return "Live"
        case .reconnecting(let attempt): return "Reconnecting (\(attempt))…"
        case .blocked(let reason): return reason
        case .error(let message): return message
        case .stopped: return "Stopped"
        }
    }

    var isLive: Bool {
        if case .streaming = self { return true }
        return false
    }

    var isProblem: Bool {
        switch self {
        case .error, .reconnecting, .blocked: return true
        default: return false
        }
    }
}
