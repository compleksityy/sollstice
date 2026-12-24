import SwiftUI
import UIKit

// MARK: - Chat screen

struct ChatView: View {
    @EnvironmentObject var app: AppState
    @State private var draft = ""
    @State private var showConversations = false
    @State private var editingMessage: Message?
    @State private var useTools = true
    @State private var useScreen = false
    @State private var didLoadDefaults = false
    @FocusState private var composerFocused: Bool

    private var activeTitle: String {
        app.activeConversation?.displayTitle ?? "New chat"
    }

    private var modelName: String {
        app.models?.selected ?? app.status?.ai.model ?? "No model"
    }

    private var lastAssistantId: String? {
        app.messages.last(where: { $0.isAssistant && !$0.content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty })?.id
    }

    var body: some View {
        NavigationStack {
            ZStack {
                Color.sBackground.ignoresSafeArea()
                VStack(spacing: 0) {
                    VStack(spacing: 8) {
                        ConnectionBanner()
                        if let error = app.errorMessage {
                            MessageBanner(kind: .error, text: error, onDismiss: { app.errorMessage = nil })
                        }
                        if let notice = app.notice {
                            MessageBanner(kind: .notice, text: notice, onDismiss: { app.notice = nil })
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.top, 6)
                    .animation(.easeInOut(duration: 0.2), value: app.errorMessage)
                    .animation(.easeInOut(duration: 0.2), value: app.notice)

                    messageList
                        .sheet(isPresented: $app.showVoicePanel) {
                            VoicePanel()
                        }
                    composer
                }
            }
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { toolbarContent }
            .sheet(isPresented: $showConversations) {
                ConversationsSheet()
            }
            .sheet(item: $editingMessage) { message in
                EditMessageSheet(message: message)
            }
            .onAppear(perform: loadDefaults)
        }
    }

    private func loadDefaults() {
        guard !didLoadDefaults else { return }
        didLoadDefaults = true
        useTools = app.prefs.useToolsByDefault
        useScreen = app.prefs.useScreenByDefault
    }

    // MARK: Toolbar

    @ToolbarContentBuilder
    private var toolbarContent: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            Button {
                showConversations = true
                Haptics.tap(app.prefs.hapticsEnabled)
            } label: {
                Image(systemName: "list.bullet")
            }
            .accessibilityLabel("Conversations")
        }
        ToolbarItem(placement: .principal) {
            VStack(spacing: 2) {
                Text(activeTitle)
                    .font(.system(size: 15, weight: .semibold, design: .rounded))
                    .foregroundStyle(Color.sForeground)
                    .lineLimit(1)
                modelMenu
            }
        }
        ToolbarItem(placement: .topBarTrailing) {
            Button {
                Task { await app.startNewConversation() }
            } label: {
                Image(systemName: "square.and.pencil")
            }
            .accessibilityLabel("New conversation")
        }
        ToolbarItemGroup(placement: .keyboard) {
            Spacer()
            Button("Done") { composerFocused = false }
        }
    }

    private var modelMenu: some View {
        Menu {
            if let models = app.models {
                if models.provider == "ollama" {
                    if models.ollama.connected {
                        ForEach(models.ollama.models) { model in
                            Button {
                                guard model.name != models.selected else { return }
                                Task { await app.switchModel(model.name) }
                            } label: {
                                if model.name == models.selected {
                                    Label(model.name, systemImage: "checkmark")
                                } else {
                                    Text(model.name)
                                }
                            }
                        }
                    } else {
                        Text("Ollama is not reachable on the PC")
                    }
                    Divider()
                } else {
                    Text("The PC uses a cloud provider. Switch to Ollama on the PC to pick a local model.")
                }
                Button {
                    Task { await app.refreshModels() }
                } label: {
                    Label("Refresh models", systemImage: "arrow.clockwise")
                }
            } else {
                Button("Load models") { Task { await app.refreshModels() } }
            }
        } label: {
            HStack(spacing: 4) {
                Circle()
                    .fill(modelDotColor)
                    .frame(width: 6, height: 6)
                Text(shortModel(modelName))
                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                    .lineLimit(1)
                Image(systemName: "chevron.down")
                    .font(.system(size: 8, weight: .bold))
            }
            .foregroundStyle(Color.sMuted)
        }
        .disabled(!app.isConnected)
        .accessibilityLabel("Model: \(modelName). Tap to switch.")
    }

    private var modelDotColor: Color {
        guard let models = app.models else { return .sMuted }
        if models.provider == "ollama" {
            return models.ollama.connected ? .sSuccess : .sDanger
        }
        return .sSuccess
    }

    private func shortModel(_ name: String) -> String {
        if name.count <= 28 { return name }
        return String(name.prefix(25)) + "…"
    }

    // MARK: Message list

    private var messageList: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 14) {
                    if app.messages.isEmpty && !app.isStreaming {
                        emptyState
                    }
                    ForEach(app.messages) { message in
                        MessageRow(
                            message: message,
                            canRegenerate: message.id == lastAssistantId && !app.isStreaming && app.isConnected,
                            onEdit: { editingMessage = message },
                            onRegenerate: { Task { await app.regenerate(useTools: useTools) } }
                        )
                    }
                    if let optimistic = app.optimisticUserText, !optimistic.isEmpty {
                        OptimisticUserBubble(text: optimistic)
                    }
                    if let plan = app.plan,
                       plan.conversationId == nil || plan.conversationId == app.activeConversationId,
                       !plan.steps.isEmpty {
                        PlanCard(plan: plan)
                    }
                    if app.isStreamingActive {
                        StreamingBubble(useTools: useTools)
                    }
                    if let approval = app.pendingApproval {
                        ApprovalCard(approval: approval)
                    }
                    Color.clear
                        .frame(height: 1)
                        .id("chat-bottom")
                }
                .padding(.horizontal, 13)
                .padding(.top, 12)
                .padding(.bottom, 10)
            }
            .scrollDismissesKeyboard(.interactively)
            .onChange(of: app.messages.count) { _, _ in
                scrollToBottom(proxy, animated: true)
            }
            .onChange(of: app.optimisticUserText) { _, _ in
                scrollToBottom(proxy, animated: true)
            }
            .onChange(of: app.streamingText) { _, _ in
                scrollToBottom(proxy, animated: false)
            }
            .onChange(of: app.pendingApproval?.requestId) { _, _ in
                scrollToBottom(proxy, animated: true)
            }
            .onChange(of: app.toolActivity.count) { _, _ in
                scrollToBottom(proxy, animated: true)
            }
            .onChange(of: app.isLoadingMessages) { _, loading in
                if !loading { scrollToBottom(proxy, animated: false) }
            }
        }
    }

    private func scrollToBottom(_ proxy: ScrollViewProxy, animated: Bool) {
        DispatchQueue.main.async {
            if animated {
                withAnimation(.easeOut(duration: 0.2)) {
                    proxy.scrollTo("chat-bottom", anchor: .bottom)
                }
            } else {
                proxy.scrollTo("chat-bottom", anchor: .bottom)
            }
        }
    }

    private var emptyState: some View {
        VStack(spacing: 16) {
            BrandMark(size: 54)
                .padding(.top, 24)
            Text("Ask Sollstice anything")
                .font(.system(size: 23, weight: .bold, design: .rounded))
                .foregroundStyle(Color.sForeground)
            if app.isLoadingMessages {
                ProgressView().tint(Color.sEmber)
            } else {
                Text("Chat with \(shortModel(modelName)) running on your PC. Turn on Sollstice agent to launch apps, search files and control your desktop — every action waits for your approval.")
                    .font(.system(size: 14.5))
                    .foregroundStyle(Color.sMuted)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 10)
                if app.isConnected {
                    VStack(spacing: 8) {
                        suggestion("What can you do on my PC?")
                        suggestion("Open Calculator")
                        suggestion("Look at my screen and tell me what is open")
                    }
                    .padding(.top, 4)
                }
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 12)
        .padding(.bottom, 18)
    }

    private func suggestion(_ text: String) -> some View {
        Button {
            draft = text
            composerFocused = true
            Haptics.tap(app.prefs.hapticsEnabled)
        } label: {
            Text(text)
                .font(.system(size: 13.5, weight: .medium))
                .foregroundStyle(Color.sForeground)
                .padding(.horizontal, 13)
                .padding(.vertical, 8)
                .background(Capsule().fill(Color.sCard))
                .overlay(Capsule().strokeBorder(Color.sBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    // MARK: Composer

    private var composer: some View {
        VStack(spacing: 8) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    toggleChip(
                        icon: "wrench.and.screwdriver.fill",
                        title: "Sollstice agent",
                        isOn: $useTools,
                        tint: .sEmber
                    )
                    toggleChip(
                        icon: "eye.fill",
                        title: "Look at screen",
                        isOn: Binding(
                            get: { useScreen },
                            set: { wanted in
                                if wanted && app.status?.permissions.screenCapture == false {
                                    app.notice = "Screen capture is turned off on the PC. Turn it on in Sollstice Desktop → Settings → Privacy."
                                    useScreen = false
                                } else {
                                    useScreen = wanted
                                }
                            }
                        ),
                        tint: .sSuccess
                    )
                }
                .padding(.horizontal, 12)
            }
            .padding(.top, 6)

            HStack(alignment: .bottom, spacing: 8) {
                Button {
                    app.showVoicePanel = true
                    Haptics.tap(app.prefs.hapticsEnabled)
                } label: {
                    Image(systemName: "mic.fill")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundStyle(Color.sEmber)
                        .frame(width: 40, height: 40)
                        .background(Circle().fill(Color.sEmberSoft))
                        .overlay(Circle().strokeBorder(Color.sEmber.opacity(0.3), lineWidth: 1))
                }
                .accessibilityLabel("Voice input")

                TextField("Message Sollstice…", text: $draft, axis: .vertical)
                    .lineLimit(1...5)
                    .font(.system(size: 16))
                    .foregroundStyle(Color.sForeground)
                    .focused($composerFocused)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .background(
                        RoundedRectangle(cornerRadius: 20, style: .continuous).fill(Color.sCard)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 20, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1)
                    )

                if app.isStreamingActive || app.isSending {
                    Button {
                        app.stopGeneration()
                    } label: {
                        Image(systemName: app.isCancelling ? "hourglass" : "stop.fill")
                            .font(.system(size: 15, weight: .bold))
                            .foregroundStyle(Color.sOnEmber)
                            .frame(width: 40, height: 40)
                            .background(Circle().fill(Color.sEmber.opacity(app.isCancelling ? 0.55 : 1)))
                    }
                    .accessibilityLabel("Stop reply")
                    .disabled(app.isCancelling)
                } else {
                    Button(action: sendDraft) {
                        Image(systemName: "arrow.up")
                            .font(.system(size: 17, weight: .bold))
                            .foregroundStyle(Color.sOnEmber)
                            .frame(width: 40, height: 40)
                            .background(Circle().fill(canSend ? Color.sEmber : Color.sMuted.opacity(0.35)))
                    }
                    .disabled(!canSend)
                    .accessibilityLabel("Send message")
                }
            }
            .padding(.horizontal, 12)

            HStack(spacing: 6) {
                if !app.isConnected && app.paired != nil {
                    Text("Reconnect to send messages.")
                } else if useTools {
                    Text(useScreen ? "Uses one fresh screenshot for this message. Actions wait for your approval." : "The agent can act on your PC, but every sensitive action waits for your approval.")
                } else {
                    Text(useScreen ? "Shares one fresh screenshot with the chat model. Nothing is stored." : "Chat only. Turn on Sollstice agent to let it act on your PC.")
                }
            }
            .font(.system(size: 11))
            .foregroundStyle(Color.sMuted)
            .multilineTextAlignment(.center)
            .padding(.horizontal, 16)
            .padding(.bottom, 6)
        }
        .background(
            Color.sBackground
                .overlay(alignment: .top) { Rectangle().fill(Color.sBorder).frame(height: 1) }
        )
    }

    private var canSend: Bool {
        !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && app.isConnected && !app.isStreaming && !app.isSending
    }

    private func sendDraft() {
        let text = draft
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        draft = ""
        composerFocused = false
        Task { await app.send(text: text, useTools: useTools, useScreen: useScreen) }
    }

    private func toggleChip(icon: String, title: String, isOn: Binding<Bool>, tint: Color) -> some View {
        Button {
            isOn.wrappedValue.toggle()
            Haptics.selection(app.prefs.hapticsEnabled)
        } label: {
            HStack(spacing: 5) {
                Image(systemName: icon).font(.system(size: 10.5, weight: .semibold))
                Text(title).font(.system(size: 12.5, weight: .semibold, design: .rounded))
            }
            .foregroundStyle(isOn.wrappedValue ? tint : Color.sMuted)
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(Capsule().fill(isOn.wrappedValue ? tint.opacity(0.14) : Color.sCard))
            .overlay(Capsule().strokeBorder(isOn.wrappedValue ? tint.opacity(0.4) : Color.sBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }
}

// MARK: - Message rows

struct MessageRow: View {
    @EnvironmentObject var app: AppState
    let message: Message
    let canRegenerate: Bool
    let onEdit: () -> Void
    let onRegenerate: () -> Void

    var body: some View {
        if message.isTool {
            ToolMessageRow(message: message)
        } else if message.isUser {
            userRow
        } else if message.isAssistant {
            if !message.content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !message.toolCalls.isEmpty {
                assistantRow
            }
        }
    }

    private var userRow: some View {
        HStack(alignment: .bottom, spacing: 6) {
            Spacer(minLength: 44)
            VStack(alignment: .trailing, spacing: 4) {
                Text(message.content)
                    .font(.system(size: app.prefs.compactMessages ? 15 : 16))
                    .foregroundStyle(Color.sForeground)
                    .textSelection(.enabled)
                    .padding(.horizontal, 13)
                    .padding(.vertical, 10)
                    .background(
                        RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.sEmberSoft)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(Color.sEmber.opacity(0.28), lineWidth: 1)
                    )
                HStack(spacing: 4) {
                    Text(SollsticeFormat.time(message.createdAt))
                        .font(.system(size: 11))
                        .foregroundStyle(Color.sMuted)
                    CopyTextButton(text: message.content)
                    Menu {
                        if !app.isStreaming && app.isConnected {
                            Button {
                                onEdit()
                            } label: {
                                Label("Edit & resend", systemImage: "pencil")
                            }
                        }
                        Button {
                            app.setDefaultConversation(app.activeConversationId)
                        } label: {
                            Label("Open this chat first on launch", systemImage: "pin")
                        }
                    } label: {
                        Image(systemName: "ellipsis")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundStyle(Color.sMuted)
                            .frame(width: 28, height: 28)
                            .contentShape(Rectangle())
                    }
                    .accessibilityLabel("Message options")
                }
            }
        }
        .contextMenu {
            Button {
                UIPasteboard.general.string = message.content
            } label: {
                Label("Copy", systemImage: "doc.on.doc")
            }
            if !app.isStreaming && app.isConnected {
                Button {
                    onEdit()
                } label: {
                    Label("Edit & resend", systemImage: "pencil")
                }
            }
        }
    }

    private var assistantRow: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 7) {
                Image(systemName: "sparkle")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(Color.sEmber)
                Text("Sollstice")
                    .font(.system(size: 12.5, weight: .semibold, design: .rounded))
                    .foregroundStyle(Color.sMuted)
                Spacer()
                Text(SollsticeFormat.time(message.createdAt))
                    .font(.system(size: 11))
                    .foregroundStyle(Color.sMuted)
            }
            if !message.content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                MarkdownView(text: message.content, compact: app.prefs.compactMessages)
            }
            if !message.images.isEmpty {
                Label("\(message.images.count) image\(message.images.count == 1 ? "" : "s") on the PC", systemImage: "photo")
                    .font(.system(size: 11.5))
                    .foregroundStyle(Color.sMuted)
            }
            HStack(spacing: 2) {
                CopyTextButton(text: message.content)
                Button {
                    app.toggleSpeak(message.content)
                } label: {
                    Image(systemName: app.voice.isSpeaking ? "speaker.wave.2.fill" : "speaker.wave.2")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(app.voice.isSpeaking ? Color.sEmber : Color.sMuted)
                        .frame(width: 28, height: 28)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel(app.voice.isSpeaking ? "Stop reading aloud" : "Read aloud")
                Spacer()
                if canRegenerate {
                    Button {
                        Haptics.tap(app.prefs.hapticsEnabled)
                        onRegenerate()
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "arrow.clockwise")
                            Text("Regenerate")
                        }
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(Color.sEmber)
                        .padding(.horizontal, 9)
                        .padding(.vertical, 5)
                        .background(Capsule().fill(Color.sEmber.opacity(0.12)))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.top, 1)
        }
        .padding(13)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous).fill(Color.sCard)
        )
        .overlay(
            RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1)
        )
        .contextMenu {
            Button {
                UIPasteboard.general.string = message.content
            } label: {
                Label("Copy", systemImage: "doc.on.doc")
            }
            Button {
                app.toggleSpeak(message.content)
            } label: {
                Label(app.voice.isSpeaking ? "Stop reading aloud" : "Read aloud", systemImage: "speaker.wave.2")
            }
            if canRegenerate {
                Button {
                    onRegenerate()
                } label: {
                    Label("Regenerate", systemImage: "arrow.clockwise")
                }
            }
        }
    }
}

struct ToolMessageRow: View {
    let message: Message
    @State private var expanded = false

    private var title: String {
        AppState.prettyToolName(message.toolName ?? "tool")
    }

    private var preview: String {
        let flat = message.content
            .replacingOccurrences(of: "\n", with: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return flat.isEmpty ? "No output" : String(flat.prefix(150))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button {
                expanded.toggle()
            } label: {
                HStack(alignment: .top, spacing: 9) {
                    IconBadge(systemName: "wrench.and.screwdriver.fill", tint: .sMuted)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title)
                            .font(.system(size: 12.5, weight: .semibold, design: .rounded))
                            .foregroundStyle(Color.sForeground)
                        Text(expanded ? "Hide tool output" : preview)
                            .font(.system(size: 12.5))
                            .foregroundStyle(Color.sMuted)
                            .lineLimit(expanded ? nil : 2)
                            .multilineTextAlignment(.leading)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 4)
                    Image(systemName: expanded ? "chevron.up" : "chevron.down")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(Color.sMuted)
                        .padding(.top, 3)
                }
            }
            .buttonStyle(.plain)

            if expanded {
                ScrollView(.horizontal, showsIndicators: false) {
                    Text(message.content)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(Color.sForeground)
                        .textSelection(.enabled)
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .background(RoundedRectangle(cornerRadius: 9).fill(Color.sElevated))
                .frame(maxHeight: 200)
            }
        }
        .padding(11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 13, style: .continuous).fill(Color.sCard.opacity(0.65)))
        .overlay(RoundedRectangle(cornerRadius: 13, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
    }
}

struct OptimisticUserBubble: View {
    let text: String

    var body: some View {
        HStack {
            Spacer(minLength: 44)
            Text(text)
                .font(.system(size: 16))
                .foregroundStyle(Color.sForeground)
                .padding(.horizontal, 13)
                .padding(.vertical, 10)
                .background(RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.sEmberSoft))
                .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(Color.sEmber.opacity(0.28), lineWidth: 1))
                .opacity(0.85)
        }
    }
}

// MARK: - Streaming bubble

struct StreamingBubble: View {
    @EnvironmentObject var app: AppState
    var useTools: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 7) {
                Image(systemName: "sparkle")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(Color.sEmber)
                Text("Sollstice")
                    .font(.system(size: 12.5, weight: .semibold, design: .rounded))
                    .foregroundStyle(Color.sMuted)
                Spacer()
                HStack(spacing: 5) {
                    ProgressView().tint(Color.sEmber).scaleEffect(0.65)
                    Text(app.thinking ? "Thinking…" : "Working…")
                        .font(.system(size: 11.5, weight: .medium))
                        .foregroundStyle(Color.sEmber)
                }
            }

            if !app.toolActivity.isEmpty {
                ToolActivityList(activities: app.toolActivity)
            }

            if !app.streamingText.isEmpty {
                MarkdownView(text: app.streamingText, compact: app.prefs.compactMessages)
            } else if app.thinking {
                Text(useTools ? "Planning on your PC. Tools and actions pause for your approval." : "Waiting for \(app.models?.selected ?? "the model") on your PC…")
                    .font(.system(size: 14))
                    .foregroundStyle(Color.sMuted)
            }

            HStack(spacing: 8) {
                Button {
                    app.stopGeneration()
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: "stop.fill").font(.system(size: 10, weight: .bold))
                        Text(app.isCancelling ? "Stopping…" : "Stop")
                    }
                }
                .buttonStyle(SoftButtonStyle(compact: true))
                .disabled(app.isCancelling)
                Spacer()
                if !app.streamingText.isEmpty {
                    CopyTextButton(text: app.streamingText)
                }
            }
        }
        .padding(13)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous).fill(Color.sCard))
        .overlay(RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous).strokeBorder(Color.sEmber.opacity(0.35), lineWidth: 1))
    }
}

struct ToolActivityList: View {
    let activities: [ToolActivity]

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(activities) { tool in
                HStack(alignment: .top, spacing: 8) {
                    toolIcon(tool)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(tool.title)
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundStyle(Color.sForeground)
                        if !tool.summary.isEmpty {
                            Text(tool.summary)
                                .font(.system(size: 12))
                                .foregroundStyle(Color.sMuted)
                                .lineLimit(2)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Spacer(minLength: 0)
                }
                .padding(8)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Color.sElevated))
            }
        }
    }

    @ViewBuilder
    private func toolIcon(_ tool: ToolActivity) -> some View {
        if tool.denied == true {
            Image(systemName: "hand.raised.fill")
                .font(.system(size: 12))
                .foregroundStyle(Color.sWarning)
                .frame(width: 18, height: 18)
        } else if tool.ok == true {
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 13))
                .foregroundStyle(Color.sSuccess)
                .frame(width: 18, height: 18)
        } else if tool.ok == false {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 12))
                .foregroundStyle(Color.sDanger)
                .frame(width: 18, height: 18)
        } else {
            ProgressView()
                .scaleEffect(0.6)
                .frame(width: 18, height: 18)
        }
    }
}

// MARK: - Plan card

struct PlanCard: View {
    let plan: PlanUpdatePayload

    private var done: Int { plan.steps.filter { $0.status == "done" }.count }
    private var total: Int { plan.steps.count }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                IconBadge(systemName: "list.bullet.clipboard.fill", tint: .sEmber)
                VStack(alignment: .leading, spacing: 1) {
                    SectionLabel("Task plan")
                    if let goal = plan.goal, !goal.isEmpty {
                        Text(goal)
                            .font(.system(size: 14, weight: .semibold, design: .rounded))
                            .foregroundStyle(Color.sForeground)
                            .lineLimit(2)
                    }
                }
                Spacer()
                Text("\(done)/\(total)")
                    .font(.system(size: 12, weight: .semibold, design: .monospaced))
                    .foregroundStyle(Color.sEmber)
            }
            VStack(alignment: .leading, spacing: 7) {
                ForEach(plan.steps) { step in
                    HStack(alignment: .top, spacing: 8) {
                        stepIcon(step.status)
                        Text(step.title)
                            .font(.system(size: 13.5))
                            .foregroundStyle(step.status == "done" || step.status == "skipped" ? Color.sMuted : Color.sForeground)
                            .strikethrough(step.status == "skipped")
                            .fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                    }
                }
            }
        }
        .cardSurface(padding: 13)
    }

    @ViewBuilder
    private func stepIcon(_ status: String) -> some View {
        switch status {
        case "done":
            Image(systemName: "checkmark.circle.fill").foregroundStyle(Color.sSuccess)
        case "in_progress":
            Image(systemName: "circle.dotted").foregroundStyle(Color.sEmber)
        case "failed":
            Image(systemName: "xmark.octagon.fill").foregroundStyle(Color.sDanger)
        case "skipped":
            Image(systemName: "minus.circle.fill").foregroundStyle(Color.sMuted)
        default:
            Image(systemName: "circle").foregroundStyle(Color.sMuted)
        }
    }
}

// MARK: - Approval card

struct ApprovalCard: View {
    @EnvironmentObject var app: AppState
    let approval: ApprovalPayload
    @State private var showArguments = false

    private var riskColor: Color {
        let lower = approval.risk.lowercased()
        if lower.contains("high") || lower.contains("danger") { return .sDanger }
        if lower.contains("medium") || lower.contains("warn") { return .sWarning }
        return .sEmber
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 11) {
            HStack(spacing: 8) {
                Image(systemName: "exclamationmark.shield.fill")
                    .foregroundStyle(riskColor)
                Text("Needs your approval")
                    .font(.system(size: 14, weight: .bold, design: .rounded))
                    .foregroundStyle(Color.sForeground)
                Spacer()
                if !approval.risk.isEmpty {
                    StatusPill(text: approval.risk.uppercased(), color: riskColor)
                }
            }
            Text(approval.title)
                .font(.system(size: 16, weight: .semibold, design: .rounded))
                .foregroundStyle(Color.sForeground)
                .fixedSize(horizontal: false, vertical: true)
            if !approval.summary.isEmpty {
                Text(approval.summary)
                    .font(.system(size: 14))
                    .foregroundStyle(Color.sMuted)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 6) {
                Image(systemName: "wrench.and.screwdriver")
                    .font(.system(size: 10))
                Text(approval.name)
                    .font(.system(size: 11.5, design: .monospaced))
            }
            .foregroundStyle(Color.sMuted)

            if !approval.argumentsText.isEmpty {
                Button {
                    showArguments.toggle()
                } label: {
                    HStack(spacing: 5) {
                        Text(showArguments ? "Hide details" : "Show details")
                        Image(systemName: showArguments ? "chevron.up" : "chevron.down")
                    }
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundStyle(Color.sEmber)
                }
                .buttonStyle(.plain)
                if showArguments {
                    ScrollView(.horizontal, showsIndicators: false) {
                        Text(approval.argumentsText)
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundStyle(Color.sForeground)
                            .textSelection(.enabled)
                            .padding(10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(maxHeight: 150)
                    .background(RoundedRectangle(cornerRadius: 10).fill(Color.sElevated))
                }
            }

            if approval.conversationId != app.activeConversationId {
                Text("This request comes from another conversation. It stays paused until you decide.")
                    .font(.system(size: 12))
                    .foregroundStyle(Color.sMuted)
            }

            Text("Sollstice is paused. Nothing happens on your PC until you choose.")
                .font(.system(size: 12))
                .foregroundStyle(Color.sMuted)

            HStack(spacing: 10) {
                Button {
                    app.resolveApproval(approved: false)
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "xmark")
                        Text("Deny")
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(SoftButtonStyle())

                Button {
                    app.resolveApproval(approved: true)
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "checkmark")
                        Text("Approve once")
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(EmberButtonStyle())
            }
            .padding(.top, 2)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous).fill(riskColor.opacity(0.09)))
        .overlay(RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous).strokeBorder(riskColor.opacity(0.45), lineWidth: 1.2))
    }
}

// MARK: - Conversations sheet

struct ConversationsSheet: View {
    @EnvironmentObject var app: AppState
    @Environment(\.dismiss) private var dismiss
    @State private var search = ""
    @State private var renaming: Conversation?
    @State private var renameText = ""
    @State private var deleting: Conversation?

    private var filtered: [Conversation] {
        let query = search.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !query.isEmpty else { return app.conversations }
        return app.conversations.filter {
            $0.displayTitle.lowercased().contains(query) || $0.preview.lowercased().contains(query)
        }
    }

    var body: some View {
        NavigationStack {
            ZStack {
                Color.sBackground.ignoresSafeArea()
                if app.conversations.isEmpty && !app.isLoadingConversations {
                    EmptyStateView(
                        icon: "bubble.left.and.bubble.right",
                        title: "No conversations yet",
                        message: "Start a chat to talk with the local models on your PC. Your history stays in sync with Sollstice Desktop.",
                        actionTitle: "New conversation",
                        action: {
                            dismiss()
                            Task { await app.startNewConversation() }
                        }
                    )
                } else {
                    List {
                        Section {
                            ForEach(filtered) { conversation in
                                conversationRow(conversation)
                                    .listRowBackground(Color.sCard)
                                    .listRowSeparatorTint(Color.sBorder)
                                    .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                                        Button(role: .destructive) {
                                            deleting = conversation
                                        } label: {
                                            Label("Delete", systemImage: "trash")
                                        }
                                        Button {
                                            renameText = conversation.title
                                            renaming = conversation
                                        } label: {
                                            Label("Rename", systemImage: "pencil")
                                        }
                                        .tint(Color.sEmber)
                                    }
                                    .contextMenu {
                                        Button {
                                            renameText = conversation.title
                                            renaming = conversation
                                        } label: {
                                            Label("Rename", systemImage: "pencil")
                                        }
                                        Button {
                                            app.setDefaultConversation(app.prefs.defaultConversationId == conversation.id ? nil : conversation.id)
                                        } label: {
                                            Label(
                                                app.prefs.defaultConversationId == conversation.id ? "Clear default" : "Open first on launch",
                                                systemImage: "pin"
                                            )
                                        }
                                        Divider()
                                        Button(role: .destructive) {
                                            deleting = conversation
                                        } label: {
                                            Label("Delete", systemImage: "trash")
                                        }
                                    }
                            }
                        } header: {
                            Text("\(app.conversations.count) conversation\(app.conversations.count == 1 ? "" : "s") · synced with your PC")
                                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                .foregroundStyle(Color.sMuted)
                        }
                    }
                    .listStyle(.plain)
                    .scrollContentBackground(.hidden)
                    .searchable(text: $search, prompt: "Search conversations")
                    .refreshable { await app.refreshConversations() }
                }
            }
            .navigationTitle("Conversations")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { dismiss() }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        dismiss()
                        Task { await app.startNewConversation() }
                    } label: {
                        Label("New conversation", systemImage: "square.and.pencil")
                    }
                }
            }
            .alert("Rename conversation", isPresented: Binding(
                get: { renaming != nil },
                set: { if !$0 { renaming = nil } }
            )) {
                TextField("Title", text: $renameText)
                Button("Save") {
                    if let conversation = renaming {
                        let title = renameText
                        Task { await app.renameConversation(id: conversation.id, title: title) }
                    }
                    renaming = nil
                }
                Button("Cancel", role: .cancel) { renaming = nil }
            }
            .confirmationDialog(
                "Delete “\(deleting?.displayTitle ?? "conversation")”?",
                isPresented: Binding(
                    get: { deleting != nil },
                    set: { if !$0 { deleting = nil } }
                ),
                titleVisibility: .visible
            ) {
                Button("Delete everywhere", role: .destructive) {
                    if let conversation = deleting {
                        Task { await app.deleteConversation(id: conversation.id) }
                    }
                    deleting = nil
                }
                Button("Cancel", role: .cancel) { deleting = nil }
            } message: {
                Text("This removes the chat and all of its messages from both the iPhone and Sollstice Desktop. It cannot be undone.")
            }
        }
        .tint(Color.sEmber)
    }

    private func conversationRow(_ conversation: Conversation) -> some View {
        Button {
            Task { await app.openConversation(conversation.id) }
            app.selectedTab = .chat
            Haptics.selection(app.prefs.hapticsEnabled)
            dismiss()
        } label: {
            HStack(alignment: .top, spacing: 10) {
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text(conversation.displayTitle)
                            .font(.system(size: 15, weight: .semibold, design: .rounded))
                            .foregroundStyle(Color.sForeground)
                            .lineLimit(1)
                        if conversation.id == app.activeConversationId {
                            Circle().fill(Color.sEmber).frame(width: 6, height: 6)
                        }
                        if app.prefs.defaultConversationId == conversation.id {
                            Image(systemName: "pin.fill")
                                .font(.system(size: 9))
                                .foregroundStyle(Color.sEmber)
                        }
                    }
                    if !conversation.preview.isEmpty {
                        Text(conversation.preview.replacingOccurrences(of: "\n", with: " "))
                            .font(.system(size: 13))
                            .foregroundStyle(Color.sMuted)
                            .lineLimit(2)
                    }
                    HStack(spacing: 8) {
                        Text(SollsticeFormat.relative(conversation.updatedAt))
                        Text("·")
                        Text("\(conversation.messageCount) message\(conversation.messageCount == 1 ? "" : "s")")
                        if app.isStreaming && app.streamingConversationId == conversation.id {
                            Text("· replying…").foregroundStyle(Color.sEmber)
                        }
                    }
                    .font(.system(size: 11))
                    .foregroundStyle(Color.sMuted)
                }
                Spacer(minLength: 0)
            }
            .padding(.vertical, 5)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

// MARK: - Edit message sheet

struct EditMessageSheet: View {
    @EnvironmentObject var app: AppState
    @Environment(\.dismiss) private var dismiss
    let message: Message
    @State private var text: String
    @State private var useTools = true
    @FocusState private var focused: Bool

    init(message: Message) {
        self.message = message
        _text = State(initialValue: message.content)
    }

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 14) {
                MessageBanner(
                    kind: .info,
                    text: "Sending an edit removes this message and every reply after it, on both the iPhone and the PC, then asks Sollstice again."
                )
                TextEditor(text: $text)
                    .font(.system(size: 16))
                    .foregroundStyle(Color.sForeground)
                    .scrollContentBackground(.hidden)
                    .focused($focused)
                    .padding(10)
                    .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.sCard))
                    .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
                    .frame(minHeight: 150)
                Toggle(isOn: $useTools) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Let Sollstice use tools")
                            .font(.system(size: 15, weight: .medium))
                        Text("Sensitive actions still wait for your approval.")
                            .font(.system(size: 12))
                            .foregroundStyle(Color.sMuted)
                    }
                }
                .tint(Color.sEmber)
                Spacer()
            }
            .padding(16)
            .background(Color.sBackground.ignoresSafeArea())
            .navigationTitle("Edit & resend")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Send") {
                        let content = text
                        dismiss()
                        Task { await app.editAndResend(messageId: message.id, newText: content, useTools: useTools) }
                    }
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
            .onAppear {
                useTools = app.prefs.useToolsByDefault
                focused = true
            }
        }
        .tint(Color.sEmber)
        .preferredColorScheme(app.prefs.theme.colorScheme)
    }
}

// MARK: - Voice panel

struct VoicePanel: View {
    @EnvironmentObject var app: AppState
    @Environment(\.dismiss) private var dismiss
    @State private var started = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 10) {
                BrandMark(size: 36)
                VStack(alignment: .leading, spacing: 1) {
                    Text("Voice")
                        .font(.system(size: 19, weight: .bold, design: .rounded))
                        .foregroundStyle(Color.sForeground)
                    Text("Speech becomes text on the iPhone. The AI runs on your PC.")
                        .font(.system(size: 12))
                        .foregroundStyle(Color.sMuted)
                }
                Spacer()
                Button {
                    app.cancelVoice()
                    dismiss()
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(Color.sMuted)
                        .frame(width: 32, height: 32)
                        .background(Circle().fill(Color.sCard))
                }
                .accessibilityLabel("Close voice")
            }

            HStack {
                Spacer()
                ZStack {
                    if app.voice.isListening {
                        Circle()
                            .fill(Color.sEmber.opacity(0.14))
                            .frame(width: 128, height: 128)
                        Circle()
                            .fill(Color.sEmber.opacity(0.22))
                            .frame(width: 96, height: 96)
                    }
                    Circle()
                        .fill(app.voice.isListening ? Color.sEmber : Color.sCard)
                        .frame(width: 68, height: 68)
                        .overlay(Circle().strokeBorder(Color.sBorder, lineWidth: 1))
                    Image(systemName: app.voice.isListening ? "mic.fill" : (app.voice.isSpeaking ? "speaker.wave.2.fill" : "mic"))
                        .font(.system(size: 25, weight: .semibold))
                        .foregroundStyle(app.voice.isListening ? Color.sOnEmber : Color.sMuted)
                }
                Spacer()
            }
            .frame(height: 128)

            Text(statusLine)
                .font(.system(size: 15, weight: .semibold, design: .rounded))
                .foregroundStyle(app.voice.isListening ? Color.sEmber : Color.sForeground)
                .frame(maxWidth: .infinity, alignment: .center)

            if app.voice.isListening {
                ScrollView {
                    Text(app.voice.transcript.isEmpty ? "Listening…" : app.voice.transcript)
                        .font(.system(size: 16))
                        .foregroundStyle(app.voice.transcript.isEmpty ? Color.sMuted : Color.sForeground)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(12)
                }
                .frame(maxHeight: 110)
                .background(RoundedRectangle(cornerRadius: 13, style: .continuous).fill(Color.sCard))
                .overlay(RoundedRectangle(cornerRadius: 13, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
            }

            if app.isStreamingActive {
                Text(app.streamingText.isEmpty ? "Sollstice is thinking on your PC…" : String(app.streamingText.prefix(260)))
                    .font(.system(size: 13.5))
                    .foregroundStyle(Color.sMuted)
                    .lineLimit(4)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }

            if let error = app.voice.errorMessage {
                MessageBanner(kind: .error, text: error, onDismiss: { app.voice.errorMessage = nil })
            }

            HStack(spacing: 10) {
                if app.voice.isListening {
                    Button("Cancel") {
                        app.cancelVoice()
                    }
                    .buttonStyle(SoftButtonStyle())
                    .frame(maxWidth: .infinity)

                    Button {
                        app.stopVoiceAndSend()
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "arrow.up")
                            Text("Send now")
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(EmberButtonStyle())
                    .disabled(app.voice.transcript.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                } else {
                    Button {
                        app.startVoice()
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "mic.fill")
                            Text("Start listening")
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(EmberButtonStyle())
                    .disabled(app.isStreaming || app.isSending)

                    if app.voice.isSpeaking {
                        Button("Stop reading") { app.voice.stopSpeaking() }
                            .buttonStyle(SoftButtonStyle())
                    }
                }
            }

            Toggle(isOn: Binding(
                get: { app.prefs.continuousVoice },
                set: { value in
                    app.prefs.continuousVoice = value
                    app.voice.continuousMode = value
                }
            )) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Continuous conversation")
                        .font(.system(size: 14.5, weight: .medium))
                    Text("Read replies aloud and listen again when Sollstice finishes.")
                        .font(.system(size: 12))
                        .foregroundStyle(Color.sMuted)
                }
            }
            .tint(Color.sEmber)

            Spacer(minLength: 0)
        }
        .padding(18)
        .background(Color.sBackground.ignoresSafeArea())
        .presentationDetents([.height(560), .large])
        .presentationDragIndicator(.visible)
        .preferredColorScheme(app.prefs.theme.colorScheme)
        .task {
            guard !started else { return }
            started = true
            await app.voice.refreshPermissions()
            if !app.voice.isListening && !app.voice.isSpeaking && !app.isStreaming {
                app.startVoice()
            }
        }
        .onDisappear {
            if app.voice.isListening {
                app.cancelVoice()
            }
        }
    }

    private var statusLine: String {
        if app.voice.isListening { return "Listening — microphone is on" }
        if app.voice.isSpeaking { return "Sollstice is speaking…" }
        if app.isStreaming { return "Sollstice is replying…" }
        return "Microphone is off"
    }
}
