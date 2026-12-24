import Combine
import SwiftUI
import UIKit

// MARK: - Remote desktop controller

/// Owns the live screen stream, pointer mapping and manual input for the
/// Desktop tab. Input goes straight to the paired PC; the Sollstice agent keeps
/// its normal approval gates, and real manual input cancels AI runs on the PC.
@MainActor
final class RemoteDesktopController: ObservableObject {
    @Published var frame: UIImage?
    @Published var frameMeta: ScreenFrameMeta?
    @Published var streamState: ScreenStreamClient.State = .idle
    @Published var monitors: [MonitorInfo] = []
    @Published var windows: [OpenWindowInfo] = []
    @Published var activeWindow: OpenWindowInfo?
    @Published var monitorOverride: Int?
    @Published var isFullscreen = false
    @Published var showControls = true
    @Published var inputError: String?
    @Published var notice: String?
    @Published var measuredFPS = 0
    @Published var isWanted = false
    @Published var isBusy = false
    @Published var showKeys = false

    private weak var app: AppState?
    private var streamClient: ScreenStreamClient?
    private var isForeground = true
    private var isConnected = false
    private var frameTimes: [Date] = []
    private var moveInFlight = false
    private var pendingMove: CGPoint?
    private var panStartRaw: CGPoint?
    private var panStartDesktop: CGPoint?
    private var panLastDesktop: CGPoint?
    private var scrollAccumX: CGFloat = 0
    private var scrollAccumY: CGFloat = 0
    private var lastSeq: UInt64 = 0

    struct ScreenLayout {
        let rect: CGRect
    }

    // MARK: Lifecycle

    func attach(app: AppState) {
        self.app = app
        isConnected = app.isConnected
        isForeground = app.scenePhase != .background
        if app.isConnected {
            Task { await refreshState() }
        }
    }

    func startIfNeeded() {
        guard let app else { return }
        if !app.prefs.allowScreenStreaming {
            streamState = .error("Live screen streaming is turned off in Settings → Privacy.")
            return
        }
        guard app.isConnected else { return }
        if !isWanted {
            startStreaming()
        }
    }

    func setConnected(_ connected: Bool) {
        guard connected != isConnected else { return }
        isConnected = connected
        if !connected {
            if isWanted {
                streamClient?.stop()
                streamClient = nil
                streamState = .reconnecting(attempt: 1)
            }
        } else {
            Task { await refreshState() }
            if isWanted && isForeground {
                openStream()
            }
        }
    }

    func setForeground(_ active: Bool) {
        guard active != isForeground else { return }
        isForeground = active
        if !active {
            if isWanted {
                streamClient?.stop()
                streamClient = nil
                frame = nil
                frameMeta = nil
                streamState = .reconnecting(attempt: 1)
            }
        } else if isWanted && isConnected {
            openStream()
            Task { await refreshState() }
        }
    }

    func shutdown() {
        isWanted = false
        isConnected = false
        showKeys = false
        streamClient?.stop()
        streamClient = nil
        frame = nil
        frameMeta = nil
        streamState = .idle
        monitors = []
        windows = []
        activeWindow = nil
        monitorOverride = nil
        isFullscreen = false
        showControls = true
        inputError = nil
        notice = nil
        measuredFPS = 0
        frameTimes = []
        lastSeq = 0
        resetPan()
        scrollAccumX = 0
        scrollAccumY = 0
    }

    func startStreaming() {
        guard let app, let desktop = app.paired else {
            showError("Pair with your PC first.")
            return
        }
        guard app.isConnected else {
            showError("Not connected to your PC yet. Reconnect from the banner.")
            return
        }
        guard app.prefs.allowScreenStreaming else {
            streamState = .error("Live screen streaming is turned off in Settings → Privacy.")
            return
        }
        _ = desktop
        isWanted = true
        inputError = nil
        openStream()
    }

    private func openStream() {
        guard let app, let desktop = app.paired, app.isConnected, isForeground else { return }
        if streamClient == nil {
            let client = ScreenStreamClient(desktop: desktop)
            client.onFrame = { [weak self] data, meta in
                self?.handleFrame(data, meta)
            }
            client.onStateChange = { [weak self] state in
                self?.handleStreamState(state)
            }
            streamClient = client
        }
        streamState = .connecting
        lastSeq = 0
        streamClient?.start(config: app.prefs.streamConfig(monitorOverride: monitorOverride))
    }

    func stopStreaming() {
        isWanted = false
        streamClient?.stop()
        streamClient = nil
        frame = nil
        frameMeta = nil
        frameTimes = []
        measuredFPS = 0
        streamState = .stopped
        resetPan()
        scrollAccumX = 0
        scrollAccumY = 0
    }

    func toggleStreaming() {
        if isWanted {
            stopStreaming()
        } else {
            startStreaming()
        }
    }

    func updateConfig() {
        guard isWanted, let app, let client = streamClient else { return }
        client.update(config: app.prefs.streamConfig(monitorOverride: monitorOverride))
    }

    func selectMonitor(_ index: Int?) {
        monitorOverride = index
        updateConfig()
    }

    var effectiveMonitor: Int? {
        if let monitorOverride { return monitorOverride }
        guard let value = app?.prefs.defaultMonitor, value >= 0 else { return nil }
        return value
    }

    var monitorTitle: String {
        if let index = effectiveMonitor, monitors.indices.contains(index) {
            return monitors[index].name
        }
        if let meta = frameMeta {
            return meta.monitorName
        }
        if let index = effectiveMonitor {
            return "Display \(index + 1)"
        }
        return "Active display"
    }

    // MARK: Stream handling

    private func handleStreamState(_ state: ScreenStreamClient.State) {
        streamState = state
        switch state {
        case .blocked:
            // Never show a stale frame over a Windows security screen.
            frame = nil
            frameMeta = nil
        case .error:
            frame = nil
            frameMeta = nil
        case .stopped:
            frame = nil
            frameMeta = nil
        default:
            break
        }
    }

    private func handleFrame(_ data: Data, _ meta: ScreenFrameMeta) {
        guard isWanted, meta.seq >= lastSeq || lastSeq == 0 else { return }
        guard let image = UIImage(data: data) else { return }
        lastSeq = meta.seq
        frame = image
        frameMeta = meta
        if !streamState.isLive {
            streamState = .streaming
        }
        let now = Date()
        frameTimes.append(now)
        frameTimes.removeAll { now.timeIntervalSince($0) > 1.25 }
        measuredFPS = Int((Double(frameTimes.count) / 1.25).rounded())
    }

    func refreshState() async {
        guard let app, app.isConnected, let api = app.api else { return }
        do {
            let state = try await api.remoteState()
            monitors = state.monitors
            windows = state.windows
            activeWindow = state.activeWindow
        } catch {
            // State refresh is best-effort; the stream and event socket keep working.
        }
    }

    // MARK: Touch mapping

    func layout(for viewSize: CGSize) -> ScreenLayout? {
        guard let meta = frameMeta, viewSize.width > 1, viewSize.height > 1,
              meta.frameWidth > 0, meta.frameHeight > 0 else { return nil }
        let viewAspect = viewSize.width / viewSize.height
        let frameAspect = CGFloat(meta.frameWidth) / CGFloat(meta.frameHeight)
        let drawSize: CGSize
        if viewAspect > frameAspect {
            drawSize = CGSize(width: viewSize.height * frameAspect, height: viewSize.height)
        } else {
            drawSize = CGSize(width: viewSize.width, height: viewSize.width / frameAspect)
        }
        let origin = CGPoint(
            x: (viewSize.width - drawSize.width) / 2,
            y: (viewSize.height - drawSize.height) / 2
        )
        return ScreenLayout(rect: CGRect(origin: origin, size: drawSize))
    }

    /// Maps a point in the on-screen video view to the monitor's real Windows
    /// pixel coordinates. The frame metadata carries the monitor's origin and
    /// native size, so multi-monitor setups with negative or offset origins work.
    func rawDesktopPoint(viewPoint: CGPoint, in viewSize: CGSize) -> CGPoint? {
        guard let meta = frameMeta, let layout = layout(for: viewSize) else { return nil }
        let xFraction = min(1, max(0, (viewPoint.x - layout.rect.minX) / layout.rect.width))
        let yFraction = min(1, max(0, (viewPoint.y - layout.rect.minY) / layout.rect.height))
        return CGPoint(
            x: CGFloat(meta.originX) + xFraction * CGFloat(meta.desktopWidth),
            y: CGFloat(meta.originY) + yFraction * CGFloat(meta.desktopHeight)
        )
    }

    func clampDesktop(_ point: CGPoint) -> CGPoint {
        guard let meta = frameMeta else { return point }
        let minX = CGFloat(meta.originX)
        let maxX = CGFloat(meta.originX + max(1, meta.desktopWidth) - 1)
        let minY = CGFloat(meta.originY)
        let maxY = CGFloat(meta.originY + max(1, meta.desktopHeight) - 1)
        return CGPoint(x: min(max(point.x, minX), maxX), y: min(max(point.y, minY), maxY))
    }

    // MARK: Manual input

    private func showError(_ message: String) {
        inputError = message
        let current = message
        Task { [weak self] in
            try? await Task.sleep(nanoseconds: 5_000_000_000)
            if self?.inputError == current { self?.inputError = nil }
        }
    }

    private func setNotice(_ message: String) {
        notice = message
        let current = message
        Task { [weak self] in
            try? await Task.sleep(nanoseconds: 4_000_000_000)
            if self?.notice == current { self?.notice = nil }
        }
    }

    private func runInput(_ body: [String: Any]) {
        guard isConnected, let api = app?.api else {
            showError("Not connected to your PC.")
            return
        }
        Task { [weak self] in
            do {
                let result = try await api.input(body)
                if let cancelled = result.cancelledRuns, cancelled > 0 {
                    self?.setNotice("Manual control paused \(cancelled) running AI task\(cancelled == 1 ? "" : "s").")
                }
            } catch {
                self?.showError(error.localizedDescription)
            }
        }
    }

    func queueMove(to point: CGPoint) {
        guard isConnected else { return }
        pendingMove = point
        guard !moveInFlight else { return }
        moveInFlight = true
        Task { [weak self] in
            await self?.drainMoves()
        }
    }

    private func drainMoves() async {
        defer { moveInFlight = false }
        while let target = pendingMove {
            pendingMove = nil
            guard let api = app?.api, isConnected else { break }
            _ = try? await api.input([
                "action": "move",
                "x": Int(target.x.rounded()),
                "y": Int(target.y.rounded())
            ])
            // Cap pointer updates at about 30 per second.
            try? await Task.sleep(nanoseconds: 32_000_000)
        }
    }

    func click(at point: CGPoint, button: String = "left", double: Bool = false) {
        let clamped = clampDesktop(point)
        runInput([
            "action": "click",
            "x": Int(clamped.x.rounded()),
            "y": Int(clamped.y.rounded()),
            "button": button,
            "double": double
        ])
    }

    func scroll(dx: CGFloat, dy: CGFloat, viewPoint: CGPoint, in viewSize: CGSize, invert: Bool) {
        guard let desktopPoint = rawDesktopPoint(viewPoint: viewPoint, in: viewSize) else { return }
        let point = clampDesktop(desktopPoint)
        scrollAccumX += dx
        scrollAccumY += dy
        let horizontal = abs(scrollAccumX) > abs(scrollAccumY) * 1.6 && abs(scrollAccumX) > 18
        let threshold: CGFloat = 18
        if horizontal {
            let steps = Int((scrollAccumX / threshold).rounded(.towardZero))
            guard steps != 0 else { return }
            scrollAccumX -= CGFloat(steps) * threshold
            let amount = max(-12, min(12, invert ? -steps : steps))
            guard amount != 0 else { return }
            runInput([
                "action": "scroll",
                "x": Int(point.x.rounded()),
                "y": Int(point.y.rounded()),
                "amount": amount,
                "horizontal": true
            ])
        } else {
            let steps = Int((scrollAccumY / threshold).rounded(.towardZero))
            guard steps != 0 else { return }
            scrollAccumY -= CGFloat(steps) * threshold
            let amount = max(-12, min(12, invert ? -steps : steps))
            guard amount != 0 else { return }
            runInput([
                "action": "scroll",
                "x": Int(point.x.rounded()),
                "y": Int(point.y.rounded()),
                "amount": amount,
                "horizontal": false
            ])
        }
    }

    // Pan gestures: one finger moves the pointer; moving and lifting performs a
    // real drag-and-drop (mouse button held from start to end). Sensitivity
    // scales the pointer travel around the start point.

    func panBegan(viewPoint: CGPoint, in viewSize: CGSize) {
        guard let raw = rawDesktopPoint(viewPoint: viewPoint, in: viewSize) else { return }
        panStartRaw = raw
        panStartDesktop = raw
        panLastDesktop = raw
        queueMove(to: raw)
    }

    private func adjustedPanPoint(viewPoint: CGPoint, in viewSize: CGSize, sensitivity: Double) -> CGPoint? {
        guard let meta = frameMeta, let startRaw = panStartRaw, let startDesktop = panStartDesktop,
              let raw = rawDesktopPoint(viewPoint: viewPoint, in: viewSize) else { return nil }
        let scale = CGFloat(min(2.0, max(0.5, sensitivity)))
        let deltaX = (raw.x - startRaw.x) * scale
        let deltaY = (raw.y - startRaw.y) * scale
        let candidate = CGPoint(x: startDesktop.x + deltaX, y: startDesktop.y + deltaY)
        let minX = CGFloat(meta.originX)
        let maxX = CGFloat(meta.originX + max(1, meta.desktopWidth) - 1)
        let minY = CGFloat(meta.originY)
        let maxY = CGFloat(meta.originY + max(1, meta.desktopHeight) - 1)
        return CGPoint(x: min(max(candidate.x, minX), maxX), y: min(max(candidate.y, minY), maxY))
    }

    func panChanged(viewPoint: CGPoint, in viewSize: CGSize, sensitivity: Double) {
        guard let point = adjustedPanPoint(viewPoint: viewPoint, in: viewSize, sensitivity: sensitivity) else { return }
        panLastDesktop = point
        queueMove(to: point)
    }

    func panEnded(viewPoint: CGPoint, in viewSize: CGSize, sensitivity: Double, dragEnabled: Bool) {
        guard let start = panStartDesktop,
              let point = adjustedPanPoint(viewPoint: viewPoint, in: viewSize, sensitivity: sensitivity) else {
            resetPan()
            return
        }
        let distance = hypot(point.x - start.x, point.y - start.y)
        resetPan()
        guard dragEnabled, distance >= 10 else { return }
        queueMove(to: point)
        let duration = min(1600, max(260, Int(distance * 0.9)))
        runInput([
            "action": "drag",
            "x1": Int(start.x.rounded()),
            "y1": Int(start.y.rounded()),
            "x2": Int(point.x.rounded()),
            "y2": Int(point.y.rounded()),
            "duration_ms": duration
        ])
    }

    func panCancelled() {
        resetPan()
    }

    private func resetPan() {
        panStartRaw = nil
        panStartDesktop = nil
        panLastDesktop = nil
    }

    func typeText(_ text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        runInput(["action": "type", "text": text])
    }

    func pressKey(_ key: String) {
        guard !key.isEmpty else { return }
        runInput(["action": "key", "key": key])
    }

    // MARK: Windows and apps

    func windowAction(_ action: String, match: String, width: Int? = nil, height: Int? = nil) {
        guard isConnected, let api = app?.api else {
            showError("Not connected to your PC.")
            return
        }
        guard !match.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        var body: [String: Any] = ["action": action, "match": match]
        if let width { body["width"] = width }
        if let height { body["height"] = height }
        Task { [weak self] in
            do {
                let result = try await api.window(body)
                if let cancelled = result.cancelledRuns, cancelled > 0 {
                    self?.setNotice("Manual control paused \(cancelled) running AI task\(cancelled == 1 ? "" : "s").")
                }
                try? await Task.sleep(nanoseconds: 350_000_000)
                await self?.refreshState()
            } catch {
                self?.showError(error.localizedDescription)
            }
        }
    }

    func resizeWindow(_ window: OpenWindowInfo) {
        let screenWidth = monitors.first?.width ?? 1920
        let screenHeight = monitors.first?.height ?? 1080
        let width = max(320, Int(Double(screenWidth) * 0.72))
        let height = max(240, Int(Double(screenHeight) * 0.72))
        windowAction("resize", match: window.title, width: width, height: height)
    }

    func launch(_ name: String) {
        guard isConnected, let api = app?.api else {
            showError("Not connected to your PC.")
            return
        }
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        isBusy = true
        Task { [weak self] in
            do {
                let result = try await api.launch(name: trimmed)
                self?.setNotice(result.summary)
                if let cancelled = result.cancelledRuns, cancelled > 0 {
                    self?.setNotice("\(result.summary) · paused \(cancelled) AI task\(cancelled == 1 ? "" : "s")")
                }
                try? await Task.sleep(nanoseconds: 600_000_000)
                await self?.refreshState()
            } catch {
                self?.showError(error.localizedDescription)
            }
            self?.isBusy = false
        }
    }
}

// MARK: - Touch capture view (UIKit gestures)

struct RemoteTouchView: UIViewRepresentable {
    var tapEnabled = true
    var doubleTapEnabled = true
    var longPressEnabled = true
    var panEnabled = true
    var scrollEnabled = true

    var onTap: (CGPoint) -> Void = { _ in }
    var onDoubleTap: (CGPoint) -> Void = { _ in }
    var onLongPress: (CGPoint) -> Void = { _ in }
    var onPanBegan: (CGPoint) -> Void = { _ in }
    var onPanChanged: (CGPoint) -> Void = { _ in }
    var onPanEnded: (CGPoint) -> Void = { _ in }
    var onPanCancelled: () -> Void = {}
    var onScroll: (CGPoint, CGFloat, CGFloat) -> Void = { _, _, _ in }

    func makeCoordinator() -> Coordinator {
        Coordinator(self)
    }

    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        view.backgroundColor = .clear
        view.isMultipleTouchEnabled = true
        let coordinator = context.coordinator

        let single = UITapGestureRecognizer(target: coordinator, action: #selector(Coordinator.handleSingleTap(_:)))
        single.numberOfTapsRequired = 1
        let double = UITapGestureRecognizer(target: coordinator, action: #selector(Coordinator.handleDoubleTap(_:)))
        double.numberOfTapsRequired = 2
        single.require(toFail: double)

        let longPress = UILongPressGestureRecognizer(target: coordinator, action: #selector(Coordinator.handleLongPress(_:)))
        longPress.minimumPressDuration = 0.42
        longPress.allowableMovement = 14

        let pan = UIPanGestureRecognizer(target: coordinator, action: #selector(Coordinator.handlePan(_:)))
        pan.minimumNumberOfTouches = 1
        pan.maximumNumberOfTouches = 1

        let twoFinger = UIPanGestureRecognizer(target: coordinator, action: #selector(Coordinator.handleTwoFingerPan(_:)))
        twoFinger.minimumNumberOfTouches = 2
        twoFinger.maximumNumberOfTouches = 2

        coordinator.singleTap = single
        coordinator.doubleTap = double
        coordinator.longPress = longPress
        coordinator.pan = pan
        coordinator.twoFingerPan = twoFinger

        for gesture in [single, double, longPress, pan, twoFinger] as [UIGestureRecognizer] {
            view.addGestureRecognizer(gesture)
        }
        return view
    }

    func updateUIView(_ view: UIView, context: Context) {
        let coordinator = context.coordinator
        coordinator.parent = self
        coordinator.singleTap?.isEnabled = tapEnabled
        coordinator.doubleTap?.isEnabled = doubleTapEnabled
        coordinator.longPress?.isEnabled = longPressEnabled
        coordinator.pan?.isEnabled = panEnabled
        coordinator.twoFingerPan?.isEnabled = scrollEnabled
    }

    final class Coordinator: NSObject {
        var parent: RemoteTouchView
        var singleTap: UITapGestureRecognizer?
        var doubleTap: UITapGestureRecognizer?
        var longPress: UILongPressGestureRecognizer?
        var pan: UIPanGestureRecognizer?
        var twoFingerPan: UIPanGestureRecognizer?
        private var lastTwoFingerTranslation: CGPoint = .zero

        init(_ parent: RemoteTouchView) {
            self.parent = parent
        }

        @objc func handleSingleTap(_ gesture: UITapGestureRecognizer) {
            guard let view = gesture.view else { return }
            parent.onTap(gesture.location(in: view))
        }

        @objc func handleDoubleTap(_ gesture: UITapGestureRecognizer) {
            guard let view = gesture.view else { return }
            parent.onDoubleTap(gesture.location(in: view))
        }

        @objc func handleLongPress(_ gesture: UILongPressGestureRecognizer) {
            guard gesture.state == .began, let view = gesture.view else { return }
            parent.onLongPress(gesture.location(in: view))
        }

        @objc func handlePan(_ gesture: UIPanGestureRecognizer) {
            guard let view = gesture.view else { return }
            let location = gesture.location(in: view)
            switch gesture.state {
            case .began:
                parent.onPanBegan(location)
            case .changed:
                parent.onPanChanged(location)
            case .ended:
                parent.onPanEnded(location)
            case .cancelled, .failed:
                parent.onPanCancelled()
            default:
                break
            }
        }

        @objc func handleTwoFingerPan(_ gesture: UIPanGestureRecognizer) {
            guard let view = gesture.view else { return }
            switch gesture.state {
            case .began:
                lastTwoFingerTranslation = .zero
            case .changed:
                let translation = gesture.translation(in: view)
                let dx = translation.x - lastTwoFingerTranslation.x
                let dy = translation.y - lastTwoFingerTranslation.y
                lastTwoFingerTranslation = translation
                if dx != 0 || dy != 0 {
                    parent.onScroll(gesture.location(in: view), dx, dy)
                }
            default:
                lastTwoFingerTranslation = .zero
            }
        }
    }
}

// MARK: - Desktop screen

struct DesktopView: View {
    @EnvironmentObject var app: AppState
    @EnvironmentObject var remote: RemoteDesktopController
    @Environment(\.scenePhase) private var scenePhase

    @State private var didAttach = false
    @State private var showSettings = false
    @State private var showApps = false
    @State private var showWindows = false
    @State private var showKeys = false
    @State private var showTypeBar = false
    @State private var showMonitorSheet = false

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if remote.isFullscreen {
                fullscreenLayout
            } else {
                normalLayout
            }
        }
        .toolbar(remote.isFullscreen ? .hidden : .visible, for: .tabBar)
        .statusBarHidden(remote.isFullscreen)
        .onAppear {
            guard !didAttach else { return }
            didAttach = true
            remote.attach(app: app)
            Task {
                await remote.refreshState()
                remote.startIfNeeded()
            }
        }
        .onChange(of: app.isConnected) { _, connected in
            remote.setConnected(connected)
        }
        .onChange(of: scenePhase) { _, phase in
            remote.setForeground(phase == .active)
        }
        .onChange(of: app.prefs.defaultMonitor) { _, _ in remote.updateConfig() }
        .onChange(of: app.prefs.streamQuality) { _, _ in remote.updateConfig() }
        .onChange(of: app.prefs.streamResolution) { _, _ in remote.updateConfig() }
        .onChange(of: app.prefs.streamFPS) { _, _ in remote.updateConfig() }
        .onChange(of: app.prefs.allowScreenStreaming) { _, allowed in
            if allowed {
                if remote.isWanted { remote.updateConfig() }
            } else {
                remote.stopStreaming()
                remote.streamState = .error("Live screen streaming is turned off in Settings → Privacy.")
            }
        }
        .sheet(isPresented: $showSettings) {
            RemoteSettingsSheet()
                .preferredColorScheme(app.prefs.theme.colorScheme)
        }
        .sheet(isPresented: $showApps) {
            AppsSheet(showKeys: $showKeys)
                .preferredColorScheme(app.prefs.theme.colorScheme)
        }
        .sheet(isPresented: $showWindows) {
            WindowsSheet()
                .preferredColorScheme(app.prefs.theme.colorScheme)
        }
        .confirmationDialog("Choose a display", isPresented: $showMonitorSheet, titleVisibility: .visible) {
            Button("Default (\(defaultMonitorLabel))") { remote.selectMonitor(nil) }
            ForEach(remote.monitors.indices, id: \.self) { index in
                let monitor = remote.monitors[index]
                Button("\(monitor.name) — \(monitor.subtitle)") { remote.selectMonitor(index) }
            }
            if remote.monitors.isEmpty {
                Button("Active display") { remote.selectMonitor(nil) }
            }
        } message: {
            Text("Pick which Windows display streams to the iPhone.")
        }
    }

    private var defaultMonitorLabel: String {
        let value = app.prefs.defaultMonitor
        if value >= 0, remote.monitors.indices.contains(value) {
            return remote.monitors[value].name
        }
        return "Active display"
    }

    // MARK: Normal (portrait / default) layout

    private var normalLayout: some View {
        VStack(spacing: 0) {
            headerBar
            screenArea
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            bottomPanel
        }
        .background(Color.sBackground)
    }

    private var headerBar: some View {
        VStack(spacing: 7) {
            ConnectionBanner()
            if let error = remote.inputError {
                MessageBanner(kind: .error, text: error, onDismiss: { remote.inputError = nil })
            }
            if let notice = remote.notice {
                MessageBanner(kind: .notice, text: notice, onDismiss: { remote.notice = nil })
            }
            if app.isStreamingActive {
                HStack {
                    aiWorkingPill
                    Spacer(minLength: 0)
                }
            }
            HStack(spacing: 10) {
                Button {
                    showMonitorSheet = true
                } label: {
                    HStack(spacing: 7) {
                        Image(systemName: "display")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(Color.sEmber)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(remote.monitorTitle)
                                .font(.system(size: 14, weight: .semibold, design: .rounded))
                                .foregroundStyle(Color.sForeground)
                                .lineLimit(1)
                            Text(streamSubtitle)
                                .font(.system(size: 11, weight: .medium, design: .monospaced))
                                .foregroundStyle(Color.sMuted)
                                .lineLimit(1)
                        }
                        Image(systemName: "chevron.down")
                            .font(.system(size: 9, weight: .bold))
                            .foregroundStyle(Color.sMuted)
                    }
                }
                .buttonStyle(.plain)

                Spacer(minLength: 6)

                if remote.isWanted {
                    Button {
                        remote.stopStreaming()
                    } label: {
                        Image(systemName: "pause.fill")
                            .font(.system(size: 12, weight: .bold))
                            .foregroundStyle(Color.sForeground)
                            .frame(width: 34, height: 34)
                            .background(Circle().fill(Color.sCard))
                            .overlay(Circle().strokeBorder(Color.sBorder, lineWidth: 1))
                    }
                    .accessibilityLabel("Pause screen stream")
                } else {
                    Button {
                        remote.startStreaming()
                    } label: {
                        Image(systemName: "play.fill")
                            .font(.system(size: 12, weight: .bold))
                            .foregroundStyle(Color.sOnEmber)
                            .frame(width: 34, height: 34)
                            .background(Circle().fill(Color.sEmber))
                    }
                    .accessibilityLabel("Start screen stream")
                }

                Button {
                    showSettings = true
                } label: {
                    Image(systemName: "slider.horizontal.3")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(Color.sForeground)
                        .frame(width: 34, height: 34)
                        .background(Circle().fill(Color.sCard))
                        .overlay(Circle().strokeBorder(Color.sBorder, lineWidth: 1))
                }
                .accessibilityLabel("Stream settings")

                Button {
                    remote.isFullscreen = true
                } label: {
                    Image(systemName: "arrow.up.left.and.arrow.down.right")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(Color.sForeground)
                        .frame(width: 34, height: 34)
                        .background(Circle().fill(Color.sCard))
                        .overlay(Circle().strokeBorder(Color.sBorder, lineWidth: 1))
                }
                .accessibilityLabel("Full screen remote desktop")
            }
        }
        .padding(.horizontal, 12)
        .padding(.top, 6)
        .padding(.bottom, 8)
        .background(Color.sBackground)
        .overlay(alignment: .bottom) { Rectangle().fill(Color.sBorder).frame(height: 1) }
    }

    private var streamSubtitle: String {
        if remote.frameMeta != nil {
            let fps = remote.measuredFPS > 0 ? remote.measuredFPS : (remote.frameMeta?.fps ?? 0)
            let width = remote.frameMeta?.frameWidth ?? 0
            let height = remote.frameMeta?.frameHeight ?? 0
            return "LIVE · \(width)×\(height) · \(fps) fps"
        }
        if remote.isWanted {
            return remote.streamState.label
        }
        return "Stream paused"
    }

    // MARK: Fullscreen layout

    private var fullscreenLayout: some View {
        ZStack {
            screenArea
                .frame(maxWidth: .infinity, maxHeight: .infinity)

            VStack(spacing: 0) {
                HStack(alignment: .top, spacing: 8) {
                    VStack(alignment: .leading, spacing: 6) {
                        if let meta = remote.frameMeta {
                            StatusPill(
                                text: "LIVE · \(meta.monitorName) · \(meta.frameWidth)×\(meta.frameHeight)",
                                color: .sSuccess
                            )
                        }
                        if app.isStreamingActive {
                            aiWorkingPill
                        }
                        if let error = remote.inputError {
                            MessageBanner(kind: .error, text: error, onDismiss: { remote.inputError = nil })
                                .frame(maxWidth: 340)
                        }
                        if let notice = remote.notice {
                            MessageBanner(kind: .notice, text: notice, onDismiss: { remote.notice = nil })
                                .frame(maxWidth: 340)
                        }
                    }
                    Spacer(minLength: 6)
                    VStack(spacing: 8) {
                        overlayCircleButton(systemName: "arrow.down.right.and.arrow.up.left", label: "Exit full screen") {
                            remote.isFullscreen = false
                            remote.showKeys = false
                            showKeys = false
                            showTypeBar = false
                        }
                        overlayCircleButton(systemName: "keyboard", label: "Keyboard controls") {
                            remote.showKeys.toggle()
                            showKeys = false
                            showTypeBar = false
                            remote.showControls = true
                        }
                        overlayCircleButton(systemName: "eye", label: "Show controls") {
                            remote.showControls.toggle()
                        }
                    }
                }
                .padding(.horizontal, 12)
                .padding(.top, 8)
                Spacer()
                if remote.showKeys || showKeys || showTypeBar {
                    VStack(spacing: 0) {
                        typeBar
                        if remote.showKeys || showKeys {
                            keyPanel(onClose: {
                                remote.showKeys = false
                                showKeys = false
                                showTypeBar = false
                            })
                        }
                    }
                    .background(Color.sCard)
                    .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
                    .padding(.horizontal, 8)
                    .padding(.bottom, 8)
                } else if remote.showControls {
                    floatingQuickBar
                        .padding(.horizontal, 8)
                        .padding(.bottom, 8)
                }
            }
        }
    }

    private var aiWorkingPill: some View {
        HStack(spacing: 8) {
            ProgressView().tint(Color.sEmber).scaleEffect(0.65)
            Text("Sollstice AI is acting — touch or type to take control")
                .font(.system(size: 11.5, weight: .semibold))
                .foregroundStyle(Color.sForeground)
                .lineLimit(2)
            Button("Stop AI") {
                app.stopGeneration()
            }
            .font(.system(size: 11.5, weight: .bold))
            .foregroundStyle(Color.sEmber)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(Capsule().fill(Color.sCard.opacity(0.95)))
        .overlay(Capsule().strokeBorder(Color.sEmber.opacity(0.45), lineWidth: 1))
    }

    private func overlayCircleButton(systemName: String, label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: systemName)
                .font(.system(size: 13, weight: .bold))
                .foregroundStyle(.white)
                .frame(width: 38, height: 38)
                .background(Circle().fill(Color.black.opacity(0.58)))
                .overlay(Circle().strokeBorder(Color.white.opacity(0.18), lineWidth: 1))
        }
        .accessibilityLabel(label)
    }

    private var floatingQuickBar: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                quickBarButton(icon: "display", title: remote.monitorTitle) { showMonitorSheet = true }
                quickBarButton(icon: remote.isWanted ? "pause.fill" : "play.fill", title: remote.isWanted ? "Pause" : "Live") {
                    remote.toggleStreaming()
                }
                quickBarButton(icon: "keyboard", title: "Keys") {
                    remote.showKeys = true
                    showKeys = false
                    showTypeBar = false
                }
                quickBarButton(icon: "text.cursor", title: "Type") {
                    remote.showKeys = false
                    showKeys = false
                    showTypeBar = true
                    remote.showControls = true
                }
                quickBarButton(icon: "square.grid.2x2", title: "Apps") { showApps = true }
                quickBarButton(icon: "macwindow.on.rectangle", title: "Windows") { showWindows = true }
                quickBarButton(icon: "slider.horizontal.3", title: "Quality") { showSettings = true }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
        }
        .background(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(Color.sCard.opacity(0.94))
        )
        .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
    }

    private func quickBarButton(icon: String, title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 5) {
                Image(systemName: icon).font(.system(size: 11, weight: .semibold))
                Text(title).font(.system(size: 12, weight: .semibold, design: .rounded)).lineLimit(1)
            }
            .foregroundStyle(Color.sForeground)
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .background(Capsule().fill(Color.sElevated))
        }
        .buttonStyle(.plain)
    }

    // MARK: Screen area

    private var screenArea: some View {
        GeometryReader { geo in
            let size = geo.size
            ZStack {
            if let frame = remote.frame, let meta = remote.frameMeta {
                Image(uiImage: frame)
                    .resizable()
                    .interpolation(.medium)
                    .aspectRatio(contentMode: .fit)
                    .frame(width: size.width, height: size.height)
                    .background(Color.black)
                    .allowsHitTesting(false)
                RemoteTouchView(
                    tapEnabled: app.prefs.tapToClick,
                    doubleTapEnabled: app.prefs.doubleTapDoubleClick,
                    longPressEnabled: app.prefs.longPressRightClick,
                    panEnabled: app.prefs.dragToMove,
                    scrollEnabled: app.prefs.twoFingerScroll,
                    onTap: { point in
                        guard app.isConnected, let mapped = remote.rawDesktopPoint(viewPoint: point, in: size) else { return }
                        Haptics.tap(app.prefs.hapticsEnabled)
                        remote.click(at: mapped, button: "left", double: false)
                    },
                    onDoubleTap: { point in
                        guard app.isConnected, let mapped = remote.rawDesktopPoint(viewPoint: point, in: size) else { return }
                        Haptics.tap(app.prefs.hapticsEnabled)
                        remote.click(at: mapped, button: "left", double: true)
                    },
                    onLongPress: { point in
                        guard app.isConnected, let mapped = remote.rawDesktopPoint(viewPoint: point, in: size) else { return }
                        Haptics.press(app.prefs.hapticsEnabled)
                        remote.click(at: mapped, button: "right", double: false)
                    },
                    onPanBegan: { point in
                        guard app.isConnected else { return }
                        remote.panBegan(viewPoint: point, in: size)
                    },
                    onPanChanged: { point in
                        guard app.isConnected else { return }
                        remote.panChanged(viewPoint: point, in: size, sensitivity: app.prefs.mouseSensitivity)
                    },
                    onPanEnded: { point in
                        guard app.isConnected else { return }
                        remote.panEnded(
                            viewPoint: point,
                            in: size,
                            sensitivity: app.prefs.mouseSensitivity,
                            dragEnabled: app.prefs.dragToMove
                        )
                    },
                    onPanCancelled: {
                        remote.panCancelled()
                    },
                    onScroll: { point, dx, dy in
                        guard app.isConnected else { return }
                        remote.scroll(dx: dx, dy: dy, viewPoint: point, in: size, invert: app.prefs.invertScroll)
                    }
                )
                .frame(width: size.width, height: size.height)

                if let warning = streamWarning(meta: meta) {
                    VStack {
                        MessageBanner(kind: .error, text: warning)
                            .padding(.horizontal, 12)
                            .padding(.top, remote.isFullscreen ? 64 : 8)
                            .allowsHitTesting(false)
                        Spacer()
                    }
                }
            } else {
                placeholderView
            }
            }
            .frame(width: size.width, height: size.height)
            .background(Color.black)
            .clipped()
        }
        .background(Color.black)
    }

    private func streamWarning(meta: ScreenFrameMeta) -> String? {
        switch remote.streamState {
        case .blocked(let reason):
            return reason
        case .error(let message):
            return message
        case .reconnecting(let attempt):
            return "PC stream interrupted. Reconnecting (\(attempt))…"
        default:
            return nil
        }
    }

    @ViewBuilder
    private var placeholderView: some View {
        VStack(spacing: 14) {
            switch remote.streamState {
            case .blocked(let reason):
                Image(systemName: "lock.shield.fill")
                    .font(.system(size: 34, weight: .medium))
                    .foregroundStyle(Color.sEmber)
                Text("Streaming paused for security")
                    .font(.system(size: 18, weight: .semibold, design: .rounded))
                    .foregroundStyle(.white)
                Text(reason)
                    .font(.system(size: 14))
                    .foregroundStyle(Color(white: 0.72))
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 28)
                Text("Live view resumes automatically when the Windows security screen closes.")
                    .font(.system(size: 12.5))
                    .foregroundStyle(Color(white: 0.5))
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 28)

            case .error(let message):
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 32, weight: .medium))
                    .foregroundStyle(Color.sWarning)
                Text("Screen stream unavailable")
                    .font(.system(size: 18, weight: .semibold, design: .rounded))
                    .foregroundStyle(.white)
                Text(message)
                    .font(.system(size: 14))
                    .foregroundStyle(Color(white: 0.72))
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 28)
                Button("Try again") { remote.startStreaming() }
                    .buttonStyle(EmberButtonStyle(compact: true))

            default:
                if app.paired == nil {
                    EmptyView()
                } else if !app.isConnected {
                    Image(systemName: "wifi.exclamationmark")
                        .font(.system(size: 32, weight: .medium))
                        .foregroundStyle(Color.sEmber)
                    Text("Connect to your PC to view the desktop")
                        .font(.system(size: 18, weight: .semibold, design: .rounded))
                        .foregroundStyle(.white)
                    Text("Sollstice will reconnect automatically. You can also retry from the banner.")
                        .font(.system(size: 14))
                        .foregroundStyle(Color(white: 0.65))
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 28)
                } else if !app.prefs.allowScreenStreaming {
                    Image(systemName: "eye.slash.fill")
                        .font(.system(size: 32, weight: .medium))
                        .foregroundStyle(Color.sEmber)
                    Text("Screen streaming is off")
                        .font(.system(size: 18, weight: .semibold, design: .rounded))
                        .foregroundStyle(.white)
                    Text("Turn on Screen streaming in Settings → Privacy to see your PC here.")
                        .font(.system(size: 14))
                        .foregroundStyle(Color(white: 0.65))
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 28)
                } else if remote.isWanted {
                    ProgressView().tint(Color.sEmber)
                    Text(remote.streamState.label)
                        .font(.system(size: 16, weight: .semibold, design: .rounded))
                        .foregroundStyle(.white)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 24)
                    Text("Waiting for the first frame from \(app.paired?.desktopName ?? "your PC").")
                        .font(.system(size: 13))
                        .foregroundStyle(Color(white: 0.6))
                } else {
                    Image(systemName: "display")
                        .font(.system(size: 34, weight: .medium))
                        .foregroundStyle(Color.sEmber)
                    Text("Live Windows desktop")
                        .font(.system(size: 19, weight: .semibold, design: .rounded))
                        .foregroundStyle(.white)
                    Text("Stream your PC screen to this iPhone and control the real mouse and keyboard. Frames stay in memory and are never recorded or saved.")
                        .font(.system(size: 14))
                        .foregroundStyle(Color(white: 0.66))
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 26)
                    Button {
                        remote.startStreaming()
                    } label: {
                        HStack(spacing: 7) {
                            Image(systemName: "play.fill")
                            Text("Start live view")
                        }
                    }
                    .buttonStyle(EmberButtonStyle())
                    .disabled(!app.isConnected)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(.vertical, 20)
        .background(Color.black)
    }

    // MARK: Bottom panel (normal mode)

    private var bottomPanel: some View {
        VStack(spacing: 0) {
            if showTypeBar || showKeys {
                typeBar
            }
            if showKeys {
                keyPanel(onClose: nil)
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    bottomChip(icon: "keyboard", title: "Keys", isActive: showKeys) {
                        showKeys.toggle()
                        Haptics.selection(app.prefs.hapticsEnabled)
                    }
                    bottomChip(icon: "text.cursor", title: "Type", isActive: showTypeBar) {
                        showTypeBar.toggle()
                    }
                    bottomChip(icon: "square.grid.2x2", title: "Apps", isActive: false) {
                        showApps = true
                    }
                    bottomChip(icon: "macwindow.on.rectangle", title: "Windows", isActive: false) {
                        showWindows = true
                    }
                    bottomChip(icon: "display", title: "Display", isActive: false) {
                        showMonitorSheet = true
                    }
                    bottomChip(icon: "slider.horizontal.3", title: "Quality", isActive: false) {
                        showSettings = true
                    }
                    bottomChip(icon: "arrow.up.left.and.arrow.down.right", title: "Full screen", isActive: false) {
                        remote.isFullscreen = true
                    }
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
            }
        }
        .background(Color.sBackground)
        .overlay(alignment: .top) { Rectangle().fill(Color.sBorder).frame(height: 1) }
    }

    private func bottomChip(icon: String, title: String, isActive: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 5) {
                Image(systemName: icon).font(.system(size: 11, weight: .semibold))
                Text(title).font(.system(size: 12.5, weight: .semibold, design: .rounded))
            }
            .foregroundStyle(isActive ? Color.sEmber : Color.sForeground)
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .background(Capsule().fill(isActive ? Color.sEmber.opacity(0.14) : Color.sCard))
            .overlay(Capsule().strokeBorder(isActive ? Color.sEmber.opacity(0.4) : Color.sBorder, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    private var typeBar: some View {
        RemoteTypeBar()
    }

    private func keyPanel(onClose: (() -> Void)?) -> some View {
        RemoteKeyPanel(onClose: onClose)
    }
}
