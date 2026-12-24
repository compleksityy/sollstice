import Foundation

enum APIError: LocalizedError {
    case invalidURL
    case transport(String)
    case server(status: Int, message: String)
    case decoding(String)

    var errorDescription: String? {
        switch self {
        case .invalidURL: return "The desktop address is not valid."
        case .transport(let message): return message
        case .server(_, let message): return message
        case .decoding(let message): return "The desktop sent an unexpected reply. \(message)"
        }
    }

    var isUnauthorized: Bool {
        if case .server(let status, _) = self { return status == 401 }
        return false
    }

    var statusCode: Int? {
        if case .server(let status, _) = self { return status }
        return nil
    }
}

/// HTTP client for the Sollstice Desktop Mobile Access API.
/// Every protected request carries `Authorization: Bearer <device token>`.
final class APIClient {
    let desktop: PairedDesktop
    private let session: URLSession
    private let decoder = JSONDecoder()
    var onUnauthorized: (() -> Void)?

    init(desktop: PairedDesktop) {
        self.desktop = desktop
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 25
        config.timeoutIntervalForResource = 90
        config.waitsForConnectivity = false
        config.requestCachePolicy = .reloadIgnoringLocalAndRemoteCacheData
        self.session = URLSession(configuration: config)
    }

    // MARK: - Unauthenticated helpers (pairing)

    private static func publicSession() -> URLSession {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 8
        config.timeoutIntervalForResource = 15
        config.waitsForConnectivity = false
        return URLSession(configuration: config)
    }

    private static func publicURL(host: String, port: Int, path: String) -> URL? {
        let cleanHost = host.trimmingCharacters(in: .whitespacesAndNewlines)
        return URL(string: "http://\(cleanHost):\(port)\(path)")
    }

    private static func decodeServerError(_ data: Data, status: Int) -> APIError {
        if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let message = obj["error"] as? String, !message.isEmpty {
            return .server(status: status, message: message)
        }
        if status == 401 { return .server(status: 401, message: "This iPhone is not paired with that PC, or the device was revoked.") }
        return .server(status: status, message: "The desktop replied with status \(status).")
    }

    /// Checks that Sollstice Desktop Mobile Access is reachable and speaks protocol 1.
    static func ping(host: String, port: Int) async throws -> PingResponse {
        guard let url = publicURL(host: host, port: port, path: "/api/ping") else { throw APIError.invalidURL }
        var request = URLRequest(url: url)
        request.httpMethod = "GET"
        do {
            let (data, response) = try await publicSession().data(for: request)
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            guard status == 200 else { throw decodeServerError(data, status: status) }
            let ping = try JSONDecoder().decode(PingResponse.self, from: data)
            guard ping.protocolNumber == 1 else {
                throw APIError.server(status: 426, message: "This PC runs a newer Sollstice Mobile protocol. Update the iPhone app.")
            }
            return ping
        } catch let error as APIError {
            throw error
        } catch {
            throw APIError.transport("Cannot reach Sollstice Desktop at \(host):\(port). Check that the PC is on, Mobile Access is enabled, Tailscale is connected on both devices, and the address is right.")
        }
    }

    /// Redeems a one-time pairing code for a per-device token.
    static func pair(host: String, port: Int, code: String, deviceName: String) async throws -> PairResponse {
        guard let url = publicURL(host: host, port: port, path: "/api/pair") else { throw APIError.invalidURL }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let body: [String: Any] = [
            "code": code,
            "name": deviceName,
            "platform": "ios"
        ]
        request.httpBody = try JSONSerialization.data(withJSONObject: body)
        do {
            let (data, response) = try await publicSession().data(for: request)
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            guard status == 200 else { throw decodeServerError(data, status: status) }
            return try JSONDecoder().decode(PairResponse.self, from: data)
        } catch let error as APIError {
            throw error
        } catch {
            throw APIError.transport("Cannot reach Sollstice Desktop at \(host):\(port). Make sure the pairing code has not expired and both devices are on the same tailnet.")
        }
    }

    // MARK: - Core request

    private func request<T: Decodable>(_ method: String, _ path: String, body: [String: Any]? = nil) async throws -> T {
        guard let base = desktop.baseURL?.absoluteString, let url = URL(string: base + path) else { throw APIError.invalidURL }
        var request = URLRequest(url: url)
        request.httpMethod = method
        request.setValue("Bearer \(desktop.token)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        if let body {
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONSerialization.data(withJSONObject: body)
        }
        do {
            let (data, response) = try await session.data(for: request)
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            if status == 401 { onUnauthorized?() }
            guard (200...299).contains(status) else { throw Self.decodeServerError(data, status: status) }
            do {
                return try decoder.decode(T.self, from: data)
            } catch {
                throw APIError.decoding(error.localizedDescription)
            }
        } catch let error as APIError {
            throw error
        } catch let error as URLError where error.code == .cancelled {
            throw error
        } catch {
            throw APIError.transport("The connection to \(desktop.desktopName) was interrupted. It will reconnect when the PC is back.")
        }
    }

    private static func encodePath(_ value: String) -> String {
        value.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? value
    }

    // MARK: - Status and models

    func status() async throws -> StatusResponse {
        try await request("GET", "/api/status")
    }

    func models() async throws -> ModelsResponse {
        try await request("GET", "/api/models")
    }

    func setModel(_ model: String) async throws -> SetModelResponse {
        try await request("POST", "/api/model", body: ["model": model])
    }

    // MARK: - Conversations

    func conversations() async throws -> [Conversation] {
        let response: ConversationsResponse = try await request("GET", "/api/conversations")
        return response.conversations
    }

    func createConversation(title: String? = nil) async throws -> Conversation {
        var body: [String: Any] = [:]
        if let title, !title.isEmpty { body["title"] = title }
        let response: ConversationResponse = try await request("POST", "/api/conversations", body: body)
        return response.conversation
    }

    func renameConversation(id: String, title: String) async throws -> Conversation {
        let response: ConversationResponse = try await request("PATCH", "/api/conversations/\(Self.encodePath(id))", body: ["title": title])
        return response.conversation
    }

    func deleteConversation(id: String) async throws {
        let _: OKResponse = try await request("DELETE", "/api/conversations/\(Self.encodePath(id))")
    }

    func messages(conversationId: String) async throws -> MessagesResponse {
        try await request("GET", "/api/conversations/\(Self.encodePath(conversationId))/messages")
    }

    // MARK: - Chat / agent

    func chat(conversationId: String?, content: String, useTools: Bool, useScreen: Bool) async throws -> SendChatResponse {
        var body: [String: Any] = [
            "content": content,
            "use_tools": useTools,
            "use_screen": useScreen
        ]
        if let conversationId, !conversationId.isEmpty { body["conversation_id"] = conversationId }
        return try await request("POST", "/api/chat", body: body)
    }

    func regenerate(conversationId: String, useTools: Bool) async throws -> SendChatResponse {
        try await request("POST", "/api/chat/regenerate", body: [
            "conversation_id": conversationId,
            "use_tools": useTools
        ])
    }

    func editMessage(conversationId: String, messageId: String, content: String, useTools: Bool) async throws -> SendChatResponse {
        try await request("POST", "/api/chat/edit", body: [
            "conversation_id": conversationId,
            "message_id": messageId,
            "content": content,
            "use_tools": useTools
        ])
    }

    func cancel(runId: String) async throws {
        let _: OKResponse = try await request("POST", "/api/chat/\(Self.encodePath(runId))/cancel")
    }

    func resolveApproval(requestId: String, approved: Bool) async throws {
        let _: OKResponse = try await request("POST", "/api/approvals/\(Self.encodePath(requestId))", body: ["approved": approved])
    }

    // MARK: - Activity

    func activity(limit: Int = 60) async throws -> ActivityResponse {
        try await request("GET", "/api/activity?limit=\(limit)")
    }

    // MARK: - Remote desktop

    func monitors() async throws -> [MonitorInfo] {
        let response: MonitorsResponse = try await request("GET", "/api/monitors")
        return response.monitors
    }

    func remoteState() async throws -> RemoteStateResponse {
        try await request("GET", "/api/remote/state")
    }

    @discardableResult
    func input(_ body: [String: Any]) async throws -> InputResult {
        try await request("POST", "/api/remote/input", body: body)
    }

    @discardableResult
    func window(_ body: [String: Any]) async throws -> InputResult {
        try await request("POST", "/api/remote/window", body: body)
    }

    @discardableResult
    func launch(name: String) async throws -> InputResult {
        try await request("POST", "/api/remote/launch", body: ["name": name])
    }

    func movePointer(x: Int, y: Int) async throws {
        try await input(["action": "move", "x": x, "y": y])
    }

    func click(x: Int, y: Int, button: String = "left", double: Bool = false) async throws {
        try await input(["action": "click", "x": x, "y": y, "button": button, "double": double])
    }

    func scroll(x: Int, y: Int, amount: Int, horizontal: Bool = false) async throws {
        try await input(["action": "scroll", "x": x, "y": y, "amount": amount, "horizontal": horizontal])
    }

    func drag(fromX: Int, fromY: Int, toX: Int, toY: Int, durationMs: Int = 450) async throws {
        try await input([
            "action": "drag",
            "x1": fromX, "y1": fromY,
            "x2": toX, "y2": toY,
            "duration_ms": durationMs
        ])
    }

    func typeText(_ text: String) async throws {
        try await input(["action": "type", "text": text])
    }

    func pressKey(_ key: String) async throws {
        try await input(["action": "key", "key": key])
    }
}
