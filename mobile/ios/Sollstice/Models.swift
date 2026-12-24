import Foundation

// MARK: - Flexible JSON value (events, tool arguments, message metadata)

enum JSONValue: Codable, Hashable {
    case string(String)
    case number(Double)
    case bool(Bool)
    case object([String: JSONValue])
    case array([JSONValue])
    case null

    init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null; return }
        if let b = try? c.decode(Bool.self) { self = .bool(b); return }
        if let n = try? c.decode(Double.self) { self = .number(n); return }
        if let s = try? c.decode(String.self) { self = .string(s); return }
        if let a = try? c.decode([JSONValue].self) { self = .array(a); return }
        if let o = try? c.decode([String: JSONValue].self) { self = .object(o); return }
        throw DecodingError.dataCorruptedError(in: c, debugDescription: "Unsupported JSON value")
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .string(let s): try c.encode(s)
        case .number(let n): try c.encode(n)
        case .bool(let b): try c.encode(b)
        case .object(let o): try c.encode(o)
        case .array(let a): try c.encode(a)
        case .null: try c.encodeNil()
        }
    }

    var stringValue: String? {
        switch self {
        case .string(let s): return s
        case .number(let n): return n == n.rounded() ? String(Int(n)) : String(n)
        case .bool(let b): return b ? "true" : "false"
        default: return nil
        }
    }

    var intValue: Int? {
        switch self {
        case .number(let n): return Int(n)
        case .string(let s): return Int(s)
        case .bool(let b): return b ? 1 : 0
        default: return nil
        }
    }

    var doubleValue: Double? {
        switch self {
        case .number(let n): return n
        case .string(let s): return Double(s)
        default: return nil
        }
    }

    var boolValue: Bool? {
        switch self {
        case .bool(let b): return b
        case .number(let n): return n != 0
        case .string(let s): return ["true", "1", "yes"].contains(s.lowercased())
        default: return nil
        }
    }

    var objectValue: [String: JSONValue]? {
        if case .object(let o) = self { return o }
        return nil
    }

    var arrayValue: [JSONValue]? {
        if case .array(let a) = self { return a }
        return nil
    }

    subscript(key: String) -> JSONValue? { objectValue?[key] }

    var humanText: String {
        switch self {
        case .string(let s): return s
        case .number(let n): return n == n.rounded() ? String(Int(n)) : String(n)
        case .bool(let b): return b ? "true" : "false"
        case .object, .array:
            if let data = try? JSONEncoder().encode(self),
               let text = String(data: data, encoding: .utf8) {
                return text
            }
            return ""
        case .null: return ""
        }
    }

    func decode<T: Decodable>(_ type: T.Type) -> T? {
        guard let data = try? JSONEncoder().encode(self) else { return nil }
        return try? JSONDecoder().decode(type, from: data)
    }
}

// MARK: - Pairing and status

struct PingResponse: Decodable {
    let ok: Bool
    let app: String
    let version: String
    let protocolNumber: Int
    let requiresAuth: Bool

    enum CodingKeys: String, CodingKey {
        case ok, app, version
        case protocolNumber = "protocol"
        case requiresAuth = "requires_auth"
    }
}

struct PairResponse: Decodable {
    let ok: Bool
    let deviceId: String
    let token: String
    let deviceName: String
    let desktopName: String

    enum CodingKeys: String, CodingKey {
        case ok, token
        case deviceId = "device_id"
        case deviceName = "device_name"
        case desktopName = "desktop_name"
    }
}

struct PairedDesktop: Codable, Equatable {
    let deviceId: String
    let token: String
    let host: String
    let port: Int
    let desktopName: String
    let deviceName: String
    let pairedAt: Date

    var baseURL: URL? {
        URL(string: "http://\(host):\(port)")
    }

    var displayAddress: String { "\(host):\(port)" }
}

struct DesktopInfo: Decodable {
    let name: String
    let app: String
    let version: String
    let protocolNumber: Int
    let platform: String

    enum CodingKeys: String, CodingKey {
        case name, app, version, platform
        case protocolNumber = "protocol"
    }
}

struct ServerInfo: Decodable {
    let running: Bool
    let address: String?
    let bindMode: String?
    let screenStreams: Int

    enum CodingKeys: String, CodingKey {
        case running, address
        case bindMode = "bind_mode"
        case screenStreams = "screen_streams"
    }
}

struct AiInfo: Decodable {
    let provider: String
    let model: String
    let ollamaUrl: String
    let streaming: Bool
    let toolsEnabled: Bool
    let maxSteps: Int

    enum CodingKeys: String, CodingKey {
        case provider, model, streaming
        case ollamaUrl = "ollama_url"
        case toolsEnabled = "tools_enabled"
        case maxSteps = "max_steps"
    }
}

struct PermissionInfo: Decodable {
    let screenCapture: Bool
    let confirmClicks: Bool
    let confirmTyping: Bool
    let confirmLaunch: Bool
    let confirmFiles: Bool
    let autoAllowPermissions: Bool

    enum CodingKeys: String, CodingKey {
        case screenCapture = "screen_capture"
        case confirmClicks = "confirm_clicks"
        case confirmTyping = "confirm_typing"
        case confirmLaunch = "confirm_launch"
        case confirmFiles = "confirm_files"
        case autoAllowPermissions = "auto_allow_permissions"
    }
}

struct SelfDeviceInfo: Decodable {
    let id: String
    let name: String
    let sessionExpireDays: Int

    enum CodingKeys: String, CodingKey {
        case id, name
        case sessionExpireDays = "session_expire_days"
    }
}

struct StatusResponse: Decodable {
    let desktop: DesktopInfo
    let server: ServerInfo
    let ai: AiInfo
    let permissions: PermissionInfo
    let historySync: Bool
    let device: SelfDeviceInfo

    enum CodingKeys: String, CodingKey {
        case desktop, server, ai, permissions, device
        case historySync = "history_sync"
    }
}

// MARK: - Ollama / models

struct OllamaModel: Decodable, Identifiable, Hashable {
    let name: String
    let size: Int64?
    let modifiedAt: String?
    let parameterSize: String?
    let quantization: String?
    let family: String?
    let capabilities: [String]?
    let supportsVisionRaw: Bool?

    var id: String { name }

    enum CodingKeys: String, CodingKey {
        case name, size, family, capabilities, details
        case modifiedAt = "modified_at"
        case parameterSize = "parameter_size"
        case quantization = "quantization"
        case supportsVisionRaw = "supports_vision"
    }

    private struct Details: Decodable {
        let parameterSize: String?
        let quantizationLevel: String?
        let family: String?

        enum CodingKeys: String, CodingKey {
            case parameterSize = "parameter_size"
            case quantizationLevel = "quantization_level"
            case family
        }
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = (try? c.decode(String.self, forKey: .name)) ?? ""
        size = try? c.decodeIfPresent(Int64.self, forKey: .size)
        modifiedAt = try? c.decodeIfPresent(String.self, forKey: .modifiedAt)
        capabilities = try? c.decodeIfPresent([String].self, forKey: .capabilities)
        supportsVisionRaw = try? c.decodeIfPresent(Bool.self, forKey: .supportsVisionRaw)
        let details = try? c.decodeIfPresent(Details.self, forKey: .details)
        parameterSize = (try? c.decodeIfPresent(String.self, forKey: .parameterSize)) ?? details?.parameterSize
        quantization = (try? c.decodeIfPresent(String.self, forKey: .quantization)) ?? details?.quantizationLevel
        family = (try? c.decodeIfPresent(String.self, forKey: .family)) ?? details?.family
    }

    var supportsVision: Bool {
        if let supportsVisionRaw { return supportsVisionRaw }
        if let capabilities, capabilities.contains(where: { $0.lowercased().contains("vision") }) { return true }
        let lower = name.lowercased()
        return lower.contains("vl") || lower.contains("vision") || lower.contains("llava") || lower.contains("moondream")
    }

    var sizeLabel: String {
        var parts: [String] = []
        if let p = parameterSize, !p.isEmpty { parts.append(p) }
        if let q = quantization, !q.isEmpty { parts.append(q) }
        let s = SollsticeFormat.bytes(size)
        if !s.isEmpty { parts.append(s) }
        return parts.joined(separator: " · ")
    }
}

struct OllamaStatus: Decodable {
    let connected: Bool
    let url: String?
    let version: String?
    let models: [OllamaModel]
    let error: String?

    enum CodingKeys: String, CodingKey { case connected, url, version, models, error }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        connected = (try? c.decode(Bool.self, forKey: .connected)) ?? false
        url = try? c.decodeIfPresent(String.self, forKey: .url)
        version = try? c.decodeIfPresent(String.self, forKey: .version)
        models = (try? c.decodeIfPresent([OllamaModel].self, forKey: .models)) ?? []
        error = try? c.decodeIfPresent(String.self, forKey: .error)
    }
}

struct ModelsResponse: Decodable {
    let ollama: OllamaStatus
    let selected: String
    let provider: String
}

struct SetModelResponse: Decodable {
    let ok: Bool
    let selected: String
    let model: String
}

// MARK: - Conversations and messages

struct Conversation: Decodable, Identifiable, Hashable {
    let id: String
    let title: String
    let createdAt: String
    let updatedAt: String
    let messageCount: Int
    let preview: String

    enum CodingKeys: String, CodingKey {
        case id, title, preview
        case createdAt = "created_at"
        case updatedAt = "updated_at"
        case messageCount = "message_count"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = (try? c.decode(String.self, forKey: .id)) ?? ""
        title = (try? c.decode(String.self, forKey: .title)) ?? "Conversation"
        createdAt = (try? c.decode(String.self, forKey: .createdAt)) ?? ""
        updatedAt = (try? c.decode(String.self, forKey: .updatedAt)) ?? createdAt
        messageCount = (try? c.decode(Int.self, forKey: .messageCount)) ?? 0
        preview = (try? c.decode(String.self, forKey: .preview)) ?? ""
    }

    var displayTitle: String {
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? "New conversation" : trimmed
    }
}

struct Message: Decodable, Identifiable, Hashable {
    let id: String
    let conversationId: String
    let role: String
    let content: String
    let images: [String]
    let toolCalls: [JSONValue]
    let toolName: String?
    let meta: JSONValue
    let createdAt: String

    enum CodingKeys: String, CodingKey {
        case id, role, content, images, meta
        case conversationId = "conversation_id"
        case toolCalls = "tool_calls"
        case toolName = "tool_name"
        case createdAt = "created_at"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = (try? c.decode(String.self, forKey: .id)) ?? UUID().uuidString
        conversationId = (try? c.decode(String.self, forKey: .conversationId)) ?? ""
        role = (try? c.decode(String.self, forKey: .role)) ?? "assistant"
        content = (try? c.decode(String.self, forKey: .content)) ?? ""
        images = (try? c.decodeIfPresent([String].self, forKey: .images)) ?? []
        toolCalls = (try? c.decodeIfPresent([JSONValue].self, forKey: .toolCalls)) ?? []
        toolName = try? c.decodeIfPresent(String.self, forKey: .toolName)
        meta = (try? c.decodeIfPresent(JSONValue.self, forKey: .meta)) ?? .null
        createdAt = (try? c.decode(String.self, forKey: .createdAt)) ?? ""
    }

    var isUser: Bool { role == "user" }
    var isTool: Bool { role == "tool" }
    var isAssistant: Bool { role == "assistant" }
}

struct ConversationsResponse: Decodable {
    let conversations: [Conversation]
}

struct ConversationResponse: Decodable {
    let conversation: Conversation
}

struct MessagesResponse: Decodable {
    let conversation: Conversation
    let messages: [Message]
}

struct SendChatResponse: Decodable {
    let runId: String?
    let conversationId: String?
    let userMessage: Message?
    let conversation: Conversation?

    enum CodingKeys: String, CodingKey {
        case conversation
        case runId = "run_id"
        case conversationId = "conversation_id"
        case userMessage = "user_message"
    }
}

struct OKResponse: Decodable {
    let ok: Bool?
}

// MARK: - Activity

struct ActionRecord: Decodable, Identifiable, Hashable {
    let id: String
    let kind: String
    let summary: String
    let approved: Bool
    let source: String
    let createdAt: String

    enum CodingKeys: String, CodingKey {
        case id, kind, summary, approved, source
        case createdAt = "created_at"
    }
}

struct ActiveRun: Decodable, Identifiable, Hashable {
    let runId: String
    let conversationId: String
    let startedHere: Bool

    var id: String { runId }

    enum CodingKeys: String, CodingKey {
        case runId = "run_id"
        case conversationId = "conversation_id"
        case startedHere = "started_here"
    }
}

struct ActivityResponse: Decodable {
    let actions: [ActionRecord]
    let activeRuns: [ActiveRun]

    enum CodingKeys: String, CodingKey {
        case actions
        case activeRuns = "active_runs"
    }
}

// MARK: - Remote desktop

struct MonitorInfo: Decodable, Identifiable, Hashable {
    let name: String
    let x: Int
    let y: Int
    let width: Int
    let height: Int
    let scaleFactor: Double?
    let primary: Bool?

    var id: String { "\(name)-\(x)-\(y)-\(width)x\(height)" }

    enum CodingKeys: String, CodingKey {
        case name, x, y, width, height, primary
        case scaleFactor = "scale_factor"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = (try? c.decode(String.self, forKey: .name)) ?? "Display"
        x = (try? c.decode(Int.self, forKey: .x)) ?? 0
        y = (try? c.decode(Int.self, forKey: .y)) ?? 0
        width = (try? c.decode(Int.self, forKey: .width)) ?? 0
        height = (try? c.decode(Int.self, forKey: .height)) ?? 0
        scaleFactor = try? c.decodeIfPresent(Double.self, forKey: .scaleFactor)
        primary = try? c.decodeIfPresent(Bool.self, forKey: .primary)
    }

    var subtitle: String {
        "\(width) × \(height)" + ((primary ?? false) ? " · Primary" : "")
    }
}

struct OpenWindowInfo: Decodable, Identifiable, Hashable {
    let title: String
    let app: String
    let pid: Int?

    var id: String { "\(app)-\(title)-\(pid ?? 0)" }
}

struct CursorPosition: Decodable, Hashable {
    let x: Int
    let y: Int
}

struct ScreenSize: Decodable, Hashable {
    let width: Int
    let height: Int
}

struct RemoteState: Decodable {
    let monitors: [MonitorInfo]
    let windows: [OpenWindowInfo]
    let activeWindow: OpenWindowInfo?
    let cursor: CursorPosition
    let screen: ScreenSize

    enum CodingKeys: String, CodingKey {
        case monitors, windows, cursor, screen
        case activeWindow = "active_window"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        monitors = (try? c.decode([MonitorInfo].self, forKey: .monitors)) ?? []
        windows = (try? c.decode([OpenWindowInfo].self, forKey: .windows)) ?? []
        activeWindow = try? c.decodeIfPresent(OpenWindowInfo.self, forKey: .activeWindow)
        cursor = (try? c.decode(CursorPosition.self, forKey: .cursor)) ?? CursorPosition(x: 0, y: 0)
        screen = (try? c.decode(ScreenSize.self, forKey: .screen)) ?? ScreenSize(width: 1920, height: 1080)
    }
}

struct RemoteStateResponse: Decodable {
    let monitors: [MonitorInfo]
    let windows: [OpenWindowInfo]
    let activeWindow: OpenWindowInfo?
    let cursor: CursorPosition
    let screen: ScreenSize

    enum CodingKeys: String, CodingKey {
        case monitors, windows, cursor, screen
        case activeWindow = "active_window"
    }
}

struct InputResult: Decodable {
    let ok: Bool
    let summary: String
    let cancelledRuns: Int?

    enum CodingKeys: String, CodingKey {
        case ok, summary
        case cancelledRuns = "cancelled_runs"
    }
}

struct MonitorsResponse: Decodable {
    let monitors: [MonitorInfo]
}

// MARK: - Screen streaming

struct ScreenMeta: Decodable {
    let type: String
    let message: String?
    let reason: String?
    let seq: UInt64?
    let monitorName: String?
    let monitorX: Int?
    let monitorY: Int?
    let originX: Int?
    let originY: Int?
    let desktopWidth: Int?
    let desktopHeight: Int?
    let frameWidth: Int?
    let frameHeight: Int?
    let scaleFactor: Double?
    let quality: Int?
    let maxWidth: Int?
    let fps: Int?

    enum CodingKeys: String, CodingKey {
        case type, message, reason, seq, quality, fps
        case monitorName = "monitor_name"
        case monitorX = "monitor_x"
        case monitorY = "monitor_y"
        case originX = "origin_x"
        case originY = "origin_y"
        case desktopWidth = "desktop_width"
        case desktopHeight = "desktop_height"
        case frameWidth = "frame_width"
        case frameHeight = "frame_height"
        case scaleFactor = "scale_factor"
        case maxWidth = "max_width"
    }

    var frame: ScreenFrameMeta? {
        guard type == "frame",
              let desktopWidth, let desktopHeight,
              let frameWidth, let frameHeight,
              desktopWidth > 0, desktopHeight > 0 else { return nil }
        return ScreenFrameMeta(
            seq: seq ?? 0,
            monitorName: monitorName ?? "Display",
            originX: originX ?? monitorX ?? 0,
            originY: originY ?? monitorY ?? 0,
            desktopWidth: desktopWidth,
            desktopHeight: desktopHeight,
            frameWidth: frameWidth,
            frameHeight: frameHeight,
            scaleFactor: scaleFactor ?? 1,
            quality: quality ?? 70,
            fps: fps ?? 12
        )
    }
}

struct ScreenFrameMeta: Equatable {
    let seq: UInt64
    let monitorName: String
    let originX: Int
    let originY: Int
    let desktopWidth: Int
    let desktopHeight: Int
    let frameWidth: Int
    let frameHeight: Int
    let scaleFactor: Double
    let quality: Int
    let fps: Int
}

// MARK: - Events

struct EventEnvelope: Decodable {
    let event: String
    let payload: JSONValue
    let at: String?

    enum CodingKeys: String, CodingKey { case event, payload, at }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        event = (try? c.decode(String.self, forKey: .event)) ?? ""
        payload = (try? c.decodeIfPresent(JSONValue.self, forKey: .payload)) ?? .null
        at = try? c.decodeIfPresent(String.self, forKey: .at)
    }
}

struct HelloPayload: Decodable {
    let deviceId: String
    let desktop: String
    let version: String
    let protocolNumber: Int
    let sessionExpireDays: Int

    enum CodingKeys: String, CodingKey {
        case desktop, version
        case deviceId = "device_id"
        case protocolNumber = "protocol"
        case sessionExpireDays = "session_expire_days"
    }
}

struct ApprovalPayload: Decodable, Identifiable, Hashable {
    let requestId: String
    let runId: String
    let conversationId: String
    let toolCallId: String?
    let name: String
    let title: String
    let summary: String
    let risk: String
    let arguments: JSONValue?

    var id: String { requestId }

    enum CodingKeys: String, CodingKey {
        case name, title, summary, risk, arguments
        case requestId = "request_id"
        case runId = "run_id"
        case conversationId = "conversation_id"
        case toolCallId = "tool_call_id"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        requestId = (try? c.decode(String.self, forKey: .requestId)) ?? ""
        runId = (try? c.decode(String.self, forKey: .runId)) ?? ""
        conversationId = (try? c.decode(String.self, forKey: .conversationId)) ?? ""
        toolCallId = try? c.decodeIfPresent(String.self, forKey: .toolCallId)
        name = (try? c.decode(String.self, forKey: .name)) ?? "action"
        title = (try? c.decode(String.self, forKey: .title)) ?? "Action needs approval"
        summary = (try? c.decode(String.self, forKey: .summary)) ?? ""
        risk = (try? c.decode(String.self, forKey: .risk)) ?? ""
        arguments = try? c.decodeIfPresent(JSONValue.self, forKey: .arguments)
    }

    var argumentsText: String {
        guard let arguments, arguments != .null else { return "" }
        return arguments.humanText
    }
}

struct DeltaPayload: Decodable {
    let runId: String?
    let conversationId: String?
    let delta: String
    let messageId: String?

    enum CodingKeys: String, CodingKey {
        case delta
        case runId = "run_id"
        case conversationId = "conversation_id"
        case messageId = "message_id"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        runId = try? c.decodeIfPresent(String.self, forKey: .runId)
        conversationId = try? c.decodeIfPresent(String.self, forKey: .conversationId)
        delta = (try? c.decode(String.self, forKey: .delta)) ?? ""
        messageId = try? c.decodeIfPresent(String.self, forKey: .messageId)
    }
}

struct RunRefPayload: Decodable {
    let runId: String?
    let conversationId: String?
    let messageId: String?

    enum CodingKeys: String, CodingKey {
        case runId = "run_id"
        case conversationId = "conversation_id"
        case messageId = "message_id"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        runId = try? c.decodeIfPresent(String.self, forKey: .runId)
        conversationId = try? c.decodeIfPresent(String.self, forKey: .conversationId)
        messageId = try? c.decodeIfPresent(String.self, forKey: .messageId)
    }
}

struct ToolEventPayload: Decodable {
    let runId: String?
    let conversationId: String?
    let toolCallId: String?
    let name: String?
    let title: String?
    let summary: String?
    let ok: Bool?
    let denied: Bool?
    let output: String?

    enum CodingKeys: String, CodingKey {
        case name, title, summary, ok, denied, output
        case runId = "run_id"
        case conversationId = "conversation_id"
        case toolCallId = "tool_call_id"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        runId = try? c.decodeIfPresent(String.self, forKey: .runId)
        conversationId = try? c.decodeIfPresent(String.self, forKey: .conversationId)
        toolCallId = try? c.decodeIfPresent(String.self, forKey: .toolCallId)
        name = try? c.decodeIfPresent(String.self, forKey: .name)
        title = try? c.decodeIfPresent(String.self, forKey: .title)
        summary = try? c.decodeIfPresent(String.self, forKey: .summary)
        ok = try? c.decodeIfPresent(Bool.self, forKey: .ok)
        denied = try? c.decodeIfPresent(Bool.self, forKey: .denied)
        output = try? c.decodeIfPresent(String.self, forKey: .output)
    }
}

struct DonePayload: Decodable {
    let runId: String?
    let conversationId: String?
    let stopped: Bool?
    let error: String?

    enum CodingKeys: String, CodingKey {
        case stopped, error
        case runId = "run_id"
        case conversationId = "conversation_id"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        runId = try? c.decodeIfPresent(String.self, forKey: .runId)
        conversationId = try? c.decodeIfPresent(String.self, forKey: .conversationId)
        stopped = try? c.decodeIfPresent(Bool.self, forKey: .stopped)
        error = try? c.decodeIfPresent(String.self, forKey: .error)
    }
}

struct NoticePayload: Decodable {
    let runId: String?
    let conversationId: String?
    let text: String?

    enum CodingKeys: String, CodingKey {
        case text
        case runId = "run_id"
        case conversationId = "conversation_id"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        runId = try? c.decodeIfPresent(String.self, forKey: .runId)
        conversationId = try? c.decodeIfPresent(String.self, forKey: .conversationId)
        text = try? c.decodeIfPresent(String.self, forKey: .text)
    }
}

struct PlanStep: Decodable, Hashable, Identifiable {
    let title: String
    let status: String

    var id: String { "\(title)-\(status)" }
}

struct PlanUpdatePayload: Decodable {
    let runId: String?
    let conversationId: String?
    let goal: String?
    let steps: [PlanStep]
    let status: String?
    let done: Int?
    let total: Int?

    enum CodingKeys: String, CodingKey {
        case goal, steps, status, done, total
        case runId = "run_id"
        case conversationId = "conversation_id"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        runId = try? c.decodeIfPresent(String.self, forKey: .runId)
        conversationId = try? c.decodeIfPresent(String.self, forKey: .conversationId)
        goal = try? c.decodeIfPresent(String.self, forKey: .goal)
        steps = (try? c.decodeIfPresent([PlanStep].self, forKey: .steps)) ?? []
        status = try? c.decodeIfPresent(String.self, forKey: .status)
        done = try? c.decodeIfPresent(Int.self, forKey: .done)
        total = try? c.decodeIfPresent(Int.self, forKey: .total)
    }
}

struct ManualControlPayload: Decodable {
    let by: String?
    let cancelledRuns: Int?

    enum CodingKeys: String, CodingKey {
        case by
        case cancelledRuns = "cancelled_runs"
    }
}

// MARK: - Pairing QR link

struct PairLink: Equatable {
    let host: String
    let port: Int
    let code: String
    let version: Int

    /// Parses `sollstice://pair?host=100.x.y.z&port=48321&code=12345678&v=1`.
    init?(url: URL) {
        guard url.scheme?.lowercased() == "sollstice",
              let comps = URLComponents(url: url, resolvingAgainstBaseURL: false),
              (url.host?.lowercased() == "pair" || comps.path.lowercased().hasPrefix("/pair")) else {
            return nil
        }
        var values: [String: String] = [:]
        for item in comps.queryItems ?? [] {
            if let value = item.value { values[item.name.lowercased()] = value }
        }
        guard let host = values["host"]?.trimmingCharacters(in: .whitespaces), !host.isEmpty,
              let portText = values["port"], let port = Int(portText), (1...65535).contains(port),
              let code = values["code"] else { return nil }
        let digits = code.filter { $0.isNumber }
        guard digits.count == 8 else { return nil }
        self.host = host
        self.port = port
        self.code = digits
        self.version = Int(values["v"] ?? "1") ?? 1
    }

    init?(rawText: String) {
        let cleaned = rawText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let url = URL(string: cleaned) else { return nil }
        self.init(url: url)
    }
}
