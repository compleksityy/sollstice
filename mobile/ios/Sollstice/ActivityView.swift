import SwiftUI

struct ActivityView: View {
    @EnvironmentObject var app: AppState
    @State private var stoppingRunId: String?
    @State private var showAllActions = false
    @State private var showAllTasks = false

    private var visibleActions: [ActionRecord] {
        showAllActions ? app.activityActions : Array(app.activityActions.prefix(12))
    }

    private var visibleTasks: [Conversation] {
        showAllTasks ? app.conversations : Array(app.conversations.prefix(10))
    }

    var body: some View {
        NavigationStack {
            ZStack {
                Color.sBackground.ignoresSafeArea()
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        ConnectionBanner()
                        if let error = app.errorMessage {
                            MessageBanner(kind: .error, text: error, onDismiss: { app.errorMessage = nil })
                        }
                        if let notice = app.notice {
                            MessageBanner(kind: .notice, text: notice, onDismiss: { app.notice = nil })
                        }
                        summaryRow
                        runningSection
                        tasksSection
                        actionsSection
                    }
                    .padding(.horizontal, 14)
                    .padding(.top, 6)
                    .padding(.bottom, 24)
                }
                .refreshable {
                    await app.refreshActivity()
                    await app.refreshConversations()
                    await app.refreshStatus(silent: true)
                }
            }
            .navigationTitle("Activity")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        Task {
                            await app.refreshActivity()
                            await app.refreshConversations(silent: true)
                            await app.refreshStatus(silent: true)
                        }
                    } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .accessibilityLabel("Refresh activity")
                }
            }
            .task {
                if app.isConnected {
                    await app.refreshActivity()
                    if app.conversations.isEmpty { await app.refreshConversations(silent: true) }
                }
            }
        }
    }

    // MARK: Summary

    private var summaryRow: some View {
        HStack(spacing: 10) {
            statCard(value: "\(app.activeRuns.count)", label: "Running now", tint: app.activeRuns.isEmpty ? .sMuted : .sEmber)
            statCard(value: "\(app.conversations.count)", label: "Conversations", tint: .sSuccess)
            statCard(value: "\(app.activityActions.count)", label: "Recent actions", tint: .sForeground)
        }
    }

    private func statCard(value: String, label: String, tint: Color) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(value)
                .font(.system(size: 24, weight: .bold, design: .rounded))
                .foregroundStyle(tint)
            Text(label)
                .font(.system(size: 11.5, weight: .medium))
                .foregroundStyle(Color.sMuted)
                .lineLimit(1)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12)
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.sCard))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
    }

    // MARK: Running now

    private var runningSection: some View {
        VStack(alignment: .leading, spacing: 9) {
            SectionLabel("Running now")
            if app.activeRuns.isEmpty {
                CardView(padding: 13) {
                    HStack(spacing: 10) {
                        IconBadge(systemName: "checkmark.circle.fill", tint: .sSuccess)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Nothing is running on your PC")
                                .font(.system(size: 14.5, weight: .semibold, design: .rounded))
                                .foregroundStyle(Color.sForeground)
                            Text(app.isConnected ? "Start a task in Chat, or ask Sollstice on the PC. Running AI tasks show here." : "Reconnect to see live tasks from your PC.")
                                .font(.system(size: 12.5))
                                .foregroundStyle(Color.sMuted)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
            } else {
                ForEach(app.activeRuns) { run in
                    runningCard(run)
                }
            }
        }
    }

    private func runningCard(_ run: ActiveRun) -> some View {
        let title = app.conversations.first(where: { $0.id == run.conversationId })?.displayTitle ?? "AI task"
        let isOwnStream = app.isStreaming && app.streamingRunId == run.runId
        return CardView(padding: 13) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 9) {
                    ProgressView().tint(Color.sEmber).scaleEffect(0.8)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title)
                            .font(.system(size: 14.5, weight: .semibold, design: .rounded))
                            .foregroundStyle(Color.sForeground)
                            .lineLimit(1)
                        Text(run.startedHere ? "Started from a phone" : "Started on the PC or another device")
                            .font(.system(size: 11.5))
                            .foregroundStyle(Color.sMuted)
                    }
                    Spacer(minLength: 0)
                    if isOwnStream {
                        StatusPill(text: "LIVE", color: .sEmber)
                    }
                }
                if isOwnStream, !app.streamingText.isEmpty {
                    Text(app.streamingText)
                        .font(.system(size: 13))
                        .foregroundStyle(Color.sMuted)
                        .lineLimit(2)
                }
                HStack(spacing: 8) {
                    Button {
                        Task {
                            await app.openConversation(run.conversationId, force: true)
                            app.selectedTab = .chat
                        }
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "bubble.left")
                            Text("View chat")
                        }
                    }
                    .buttonStyle(SoftButtonStyle(compact: true))

                    Button {
                        stoppingRunId = run.runId
                        Task {
                            await app.cancelRun(run.runId)
                            stoppingRunId = nil
                        }
                    } label: {
                        HStack(spacing: 5) {
                            if stoppingRunId == run.runId {
                                ProgressView().scaleEffect(0.6).tint(Color.sEmber)
                            } else {
                                Image(systemName: "stop.fill")
                            }
                            Text("Interrupt task")
                        }
                    }
                    .buttonStyle(SoftButtonStyle(compact: true))
                    .disabled(stoppingRunId == run.runId)
                    Spacer(minLength: 0)
                }
            }
        }
    }

    // MARK: Tasks / conversations

    private var tasksSection: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                SectionLabel("AI tasks & conversations")
                Spacer()
                Button {
                    app.selectedTab = .chat
                    Task { await app.startNewConversation() }
                } label: {
                    Label("New task", systemImage: "plus")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(Color.sEmber)
                }
            }
            if app.conversations.isEmpty {
                CardView(padding: 13) {
                    Text("No conversations yet. Ask Sollstice to do something on your PC — tasks and their progress appear here.")
                        .font(.system(size: 13))
                        .foregroundStyle(Color.sMuted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else {
                VStack(spacing: 8) {
                    ForEach(visibleTasks) { conversation in
                        taskRow(conversation)
                    }
                }
                if app.conversations.count > 10 {
                    Button(showAllTasks ? "Show fewer" : "Show all \(app.conversations.count) conversations") {
                        showAllTasks.toggle()
                    }
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(Color.sEmber)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
                }
            }
        }
    }

    private func taskRow(_ conversation: Conversation) -> some View {
        let isActive = app.isStreaming && app.streamingConversationId == conversation.id
        return Button {
            Task { await app.openConversation(conversation.id) }
            app.selectedTab = .chat
            Haptics.selection(app.prefs.hapticsEnabled)
        } label: {
            HStack(alignment: .top, spacing: 10) {
                IconBadge(
                    systemName: isActive ? "sparkles" : "bubble.left.and.bubble.right",
                    tint: isActive ? .sEmber : .sMuted
                )
                VStack(alignment: .leading, spacing: 3) {
                    Text(conversation.displayTitle)
                        .font(.system(size: 14.5, weight: .semibold, design: .rounded))
                        .foregroundStyle(Color.sForeground)
                        .lineLimit(1)
                    if !conversation.preview.isEmpty {
                        Text(conversation.preview.replacingOccurrences(of: "\n", with: " "))
                            .font(.system(size: 12.5))
                            .foregroundStyle(Color.sMuted)
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                    }
                    HStack(spacing: 6) {
                        Text(SollsticeFormat.relative(conversation.updatedAt))
                        Text("·")
                        Text("\(conversation.messageCount) message\(conversation.messageCount == 1 ? "" : "s")")
                        if isActive {
                            Text("· replying…").foregroundStyle(Color.sEmber)
                        }
                    }
                    .font(.system(size: 11))
                    .foregroundStyle(Color.sMuted)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(Color.sMuted)
                    .padding(.top, 8)
            }
            .padding(12)
            .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.sCard))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(isActive ? Color.sEmber.opacity(0.4) : Color.sBorder, lineWidth: 1)
            )
        }
        .buttonStyle(.plain)
        .contextMenu {
            Button {
                app.setDefaultConversation(app.prefs.defaultConversationId == conversation.id ? nil : conversation.id)
            } label: {
                Label(
                    app.prefs.defaultConversationId == conversation.id ? "Clear default" : "Open first on launch",
                    systemImage: "pin"
                )
            }
            Button {
                Task { await app.deleteConversation(id: conversation.id) }
            } label: {
                Label("Delete conversation", systemImage: "trash")
            }
        }
    }

    // MARK: Recent actions

    private var actionsSection: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                SectionLabel("Recent actions on the PC")
                Spacer()
                Text("\(app.activityActions.count)")
                    .font(.system(size: 12, weight: .semibold, design: .monospaced))
                    .foregroundStyle(Color.sMuted)
            }
            if app.activityActions.isEmpty {
                CardView(padding: 13) {
                    Text("Mouse clicks, typed text, launched apps, model switches and approved agent actions are logged here by Sollstice Desktop.")
                        .font(.system(size: 13))
                        .foregroundStyle(Color.sMuted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else {
                CardView(padding: 0) {
                    VStack(spacing: 0) {
                        ForEach(visibleActions) { action in
                            actionRow(action)
                            if action.id != visibleActions.last?.id {
                                Rectangle().fill(Color.sBorder).frame(height: 1).padding(.leading, 46)
                            }
                        }
                    }
                }
                if app.activityActions.count > 12 {
                    Button(showAllActions ? "Show fewer" : "Show all \(app.activityActions.count) actions") {
                        showAllActions.toggle()
                    }
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(Color.sEmber)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
                }
            }
        }
    }

    private func actionRow(_ action: ActionRecord) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: actionIcon(action.kind))
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(Color.sEmber)
                .frame(width: 28, height: 28)
                .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.sEmber.opacity(0.1)))
            VStack(alignment: .leading, spacing: 3) {
                Text(action.summary)
                    .font(.system(size: 13.5))
                    .foregroundStyle(Color.sForeground)
                    .fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 6) {
                    Text(sourceLabel(action.source))
                    Text("·")
                    Text(SollsticeFormat.relative(action.createdAt))
                    if !action.approved {
                        Text("· not approved").foregroundStyle(Color.sWarning)
                    }
                }
                .font(.system(size: 11))
                .foregroundStyle(Color.sMuted)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
    }

    private func actionIcon(_ kind: String) -> String {
        let lower = kind.lowercased()
        if lower.contains("click") { return "hand.tap.fill" }
        if lower.contains("scroll") { return "arrow.up.arrow.down" }
        if lower.contains("drag") { return "hand.draw.fill" }
        if lower.contains("type") || lower.contains("key") { return "keyboard.fill" }
        if lower.contains("launch") { return "arrow.up.forward.app.fill" }
        if lower.contains("window") { return "macwindow" }
        if lower.contains("approval") { return "checkmark.shield.fill" }
        if lower.contains("model") { return "cpu" }
        if lower.contains("screen") || lower.contains("screenshot") { return "eye.fill" }
        return "bolt.fill"
    }

    private func sourceLabel(_ source: String) -> String {
        switch source.lowercased() {
        case "mobile": return "From iPhone"
        case "agent": return "Sollstice agent"
        case "desktop": return "On the PC"
        default: return source.isEmpty ? "Sollstice" : source.capitalized
        }
    }
}
