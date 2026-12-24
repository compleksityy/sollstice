import AVFoundation
import SwiftUI
import UIKit

// MARK: - Root

struct RootView: View {
    @EnvironmentObject var app: AppState
    @EnvironmentObject var remote: RemoteDesktopController
    @Environment(\.scenePhase) private var scenePhase

    var body: some View {
        Group {
            if app.paired == nil {
                PairView(embedded: false)
            } else {
                MainTabsView()
                    .environmentObject(remote)
            }
        }
        .preferredColorScheme(app.prefs.theme.colorScheme)
        .tint(Color.sEmber)
        .task { await app.bootstrap() }
        .onChange(of: scenePhase) { _, newPhase in
            app.setScenePhase(newPhase)
            remote.setForeground(newPhase == .active)
        }
        .onChange(of: app.paired?.deviceId) { oldValue, newValue in
            if oldValue != newValue {
                remote.shutdown()
            }
        }
        .onOpenURL { url in
            app.handleDeepLink(url)
        }
        .sheet(isPresented: $app.showPairSheet) {
            NavigationStack {
                PairView(embedded: true)
            }
            .preferredColorScheme(app.prefs.theme.colorScheme)
        }
    }
}

struct MainTabsView: View {
    @EnvironmentObject var app: AppState

    var body: some View {
        TabView(selection: $app.selectedTab) {
            ChatView()
                .tabItem { Label("Chat", systemImage: "bubble.left.and.bubble.right.fill") }
                .tag(AppTab.chat)
                .badge(app.pendingApproval != nil ? 1 : 0)

            DesktopView()
                .tabItem { Label("Desktop", systemImage: "display") }
                .tag(AppTab.desktop)

            ActivityView()
                .tabItem { Label("Activity", systemImage: "clock.arrow.circlepath") }
                .tag(AppTab.activity)
                .badge(app.activeRuns.isEmpty ? 0 : app.activeRuns.count)

            SettingsView()
                .tabItem { Label("Settings", systemImage: "gearshape.fill") }
                .tag(AppTab.settings)
        }
        .tint(Color.sEmber)
    }
}

// MARK: - Connection banner

struct ConnectionBanner: View {
    @EnvironmentObject var app: AppState

    var body: some View {
        switch app.connection {
        case .connecting:
            banner(
                tint: .sWarning,
                icon: "arrow.triangle.2.circlepath",
                title: "Connecting to \(app.paired?.desktopName ?? "your PC")…",
                detail: app.paired?.displayAddress ?? "",
                showSpinner: true,
                buttonTitle: nil,
                action: nil
            )

        case .reconnecting(let attempt, let reason):
            banner(
                tint: .sWarning,
                icon: "wifi.exclamationmark",
                title: "PC offline — retrying (\(attempt))",
                detail: reason,
                showSpinner: true,
                buttonTitle: "Retry now",
                action: { app.reconnect() }
            )

        case .kicked(let message):
            banner(
                tint: .sEmber,
                icon: "bolt.slash.fill",
                title: "Disconnected by your PC",
                detail: message,
                showSpinner: false,
                buttonTitle: "Reconnect",
                action: { app.reconnect() }
            )

        case .connected, .unpaired:
            EmptyView()
        }
    }

    private func banner(
        tint: Color,
        icon: String,
        title: String,
        detail: String,
        showSpinner: Bool,
        buttonTitle: String?,
        action: (() -> Void)?
    ) -> some View {
        HStack(alignment: .center, spacing: 10) {
            if showSpinner {
                ProgressView()
                    .tint(tint)
                    .scaleEffect(0.8)
            } else {
                Image(systemName: icon)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(tint)
            }
            VStack(alignment: .leading, spacing: 1) {
                Text(title)
                    .font(.system(size: 13.5, weight: .semibold, design: .rounded))
                    .foregroundStyle(Color.sForeground)
                if !detail.isEmpty {
                    Text(detail)
                        .font(.system(size: 11.5))
                        .foregroundStyle(Color.sMuted)
                        .lineLimit(2)
                }
            }
            Spacer(minLength: 6)
            if let buttonTitle, let action {
                Button(buttonTitle, action: action)
                    .buttonStyle(EmberButtonStyle(compact: true))
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(RoundedRectangle(cornerRadius: 13, style: .continuous).fill(tint.opacity(0.11)))
        .overlay(RoundedRectangle(cornerRadius: 13, style: .continuous).strokeBorder(tint.opacity(0.28), lineWidth: 1))
    }
}

// MARK: - Pairing screen

struct PairView: View {
    @EnvironmentObject var app: AppState
    @Environment(\.dismiss) private var dismiss
    var embedded: Bool = false

    @State private var host = ""
    @State private var portText = "48321"
    @State private var code = ""
    @State private var deviceName = ""
    @State private var isPairing = false
    @State private var errorText: String?
    @State private var showScanner = false
    @State private var didLoadDefaults = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                if !embedded {
                    header
                }
                if let pairingNotice = app.pairingNotice {
                    MessageBanner(kind: .error, text: pairingNotice)
                }
                if let errorText {
                    MessageBanner(kind: .error, text: errorText, onDismiss: { self.errorText = nil })
                }

                stepsCard
                scanCard
                manualCard
                privacyCard
            }
            .padding(20)
            .padding(.bottom, 24)
            .frame(maxWidth: 560)
            .frame(maxWidth: .infinity)
        }
        .background(Color.sBackground.ignoresSafeArea())
        .scrollDismissesKeyboard(.interactively)
        .navigationTitle(embedded ? "Pair another desktop" : "")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if embedded {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
            }
        }
        .onAppear(perform: loadDefaults)
        .onChange(of: app.pendingPairLink) { _, link in
            if let link { apply(link) }
        }
        .sheet(isPresented: $showScanner) {
            QRScannerView { raw in
                showScanner = false
                handleScan(raw)
            }
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 12) {
            BrandMark(size: 62)
            Text("Sollstice")
                .font(.system(size: 34, weight: .bold, design: .rounded))
                .foregroundStyle(Color.sForeground)
            Text("Your Windows PC, in your pocket.")
                .font(.system(size: 17, weight: .medium, design: .rounded))
                .foregroundStyle(Color.sEmber)
            Text("See and control your desktop, chat with local Ollama models and run Sollstice agent tasks from your iPhone. Everything goes through your private connection — never the public internet.")
                .font(.system(size: 14.5))
                .foregroundStyle(Color.sMuted)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.top, 16)
    }

    private var stepsCard: some View {
        CardView {
            VStack(alignment: .leading, spacing: 12) {
                SectionLabel("Pair in 3 steps")
                step(1, "On your PC, open Sollstice Desktop → Settings → Mobile Access.")
                step(2, "Turn on Mobile Access and choose Tailscale. Click Generate pairing QR code.")
                step(3, "Scan the code below. The code works once and expires after 2 minutes.")
            }
        }
    }

    private func step(_ number: Int, _ text: String) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Text("\(number)")
                .font(.system(size: 12, weight: .bold, design: .monospaced))
                .foregroundStyle(Color.sOnEmber)
                .frame(width: 22, height: 22)
                .background(Circle().fill(Color.sEmber))
            Text(text)
                .font(.system(size: 14.5))
                .foregroundStyle(Color.sForeground)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private var scanCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Button {
                showScanner = true
            } label: {
                HStack(spacing: 10) {
                    Image(systemName: "qrcode.viewfinder")
                        .font(.system(size: 18, weight: .semibold))
                    Text("Scan pairing QR code")
                    Spacer()
                    Image(systemName: "chevron.right")
                        .font(.system(size: 12, weight: .bold))
                        .opacity(0.7)
                }
            }
            .buttonStyle(EmberButtonStyle())
            .disabled(isPairing)
            if embedded {
                Text("Pairing replaces the desktop currently connected to this iPhone.")
                    .font(.system(size: 12.5))
                    .foregroundStyle(Color.sMuted)
            }
        }
    }

    private var manualCard: some View {
        CardView {
            VStack(alignment: .leading, spacing: 13) {
                SectionLabel("Or enter the details")
                fieldLabel("PC address (Tailscale IP or local IP)")
                TextField("100.x.y.z", text: $host)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .keyboardType(.URL)
                    .font(.system(size: 16, design: .monospaced))
                    .padding(11)
                    .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Color.sElevated))
                    .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))

                HStack(alignment: .top, spacing: 10) {
                    VStack(alignment: .leading, spacing: 6) {
                        fieldLabel("Port")
                        TextField("48321", text: $portText)
                            .keyboardType(.numberPad)
                            .font(.system(size: 16, design: .monospaced))
                            .padding(11)
                            .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Color.sElevated))
                            .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
                    }
                    .frame(width: 104)
                    VStack(alignment: .leading, spacing: 6) {
                        fieldLabel("8-digit pairing code")
                        TextField("1234 5678", text: $code)
                            .keyboardType(.numberPad)
                            .font(.system(size: 16, weight: .semibold, design: .monospaced))
                            .padding(11)
                            .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Color.sElevated))
                            .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
                            .onChange(of: code) { _, newValue in
                                let digits = String(newValue.filter { $0.isNumber }.prefix(8))
                                if digits != newValue { code = digits }
                            }
                    }
                }

                fieldLabel("Name for this iPhone")
                TextField("My iPhone", text: $deviceName)
                    .textInputAutocapitalization(.words)
                    .autocorrectionDisabled()
                    .padding(11)
                    .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(Color.sElevated))
                    .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))

                Button {
                    submitManual()
                } label: {
                    HStack(spacing: 8) {
                        if isPairing {
                            ProgressView().tint(Color.sOnEmber).scaleEffect(0.85)
                            Text("Pairing…")
                        } else {
                            Image(systemName: "link")
                            Text(embedded ? "Replace pairing" : "Pair with this PC")
                        }
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(EmberButtonStyle())
                .disabled(isPairing || host.trimmingCharacters(in: .whitespaces).isEmpty || code.count != 8)
                .opacity((isPairing || host.trimmingCharacters(in: .whitespaces).isEmpty || code.count != 8) ? 0.55 : 1)
            }
        }
    }

    private var privacyCard: some View {
        CardView {
            VStack(alignment: .leading, spacing: 9) {
                HStack(spacing: 8) {
                    Image(systemName: "lock.shield.fill").foregroundStyle(Color.sEmber)
                    Text("Private by design")
                        .font(.system(size: 15, weight: .semibold, design: .rounded))
                        .foregroundStyle(Color.sForeground)
                }
                Text("Sollstice Mobile only talks to your PC over your Tailscale tailnet (WireGuard encrypted) or your own Wi-Fi. Each iPhone gets its own revocable device token stored in the iOS Keychain. No account, no cloud relay, no port forwarding.")
                    .font(.system(size: 13.5))
                    .foregroundStyle(Color.sMuted)
                    .fixedSize(horizontal: false, vertical: true)
                Text("Tailscale not set up yet? Install Tailscale on the PC and the iPhone, sign in with the same account, then choose “Tailscale” as the network in Mobile Access.")
                    .font(.system(size: 13.5))
                    .foregroundStyle(Color.sMuted)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func fieldLabel(_ text: String) -> some View {
        Text(text.uppercased())
            .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
            .tracking(0.8)
            .foregroundStyle(Color.sMuted)
    }

    private func loadDefaults() {
        guard !didLoadDefaults else { return }
        didLoadDefaults = true
        deviceName = UIDevice.current.name
        if let link = app.pendingPairLink {
            apply(link)
        }
    }

    private func apply(_ link: PairLink) {
        host = link.host
        portText = String(link.port)
        code = link.code
        app.pendingPairLink = nil
        errorText = nil
    }

    private func handleScan(_ raw: String) {
        guard let link = PairLink(rawText: raw) else {
            errorText = "That QR code is not a Sollstice Mobile Access pairing code. Generate a new code in Sollstice Desktop → Settings → Mobile Access."
            Haptics.error(true)
            return
        }
        apply(link)
        submitManual()
    }

    private func submitManual() {
        guard !isPairing else { return }
        let trimmedHost = host.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedHost.isEmpty else {
            errorText = "Enter the PC address shown under the QR code."
            return
        }
        guard let port = Int(portText.trimmingCharacters(in: .whitespaces)), (1...65535).contains(port) else {
            errorText = "The port must be a number from 1 to 65535."
            return
        }
        errorText = nil
        isPairing = true
        Haptics.tap(true)
        Task {
            do {
                try await app.pair(host: trimmedHost, port: port, code: code, deviceName: deviceName)
                Haptics.success(true)
                isPairing = false
                if embedded { dismiss() }
            } catch {
                errorText = error.localizedDescription
                isPairing = false
                Haptics.error(true)
            }
        }
    }
}

// MARK: - QR scanner

struct QRScannerView: View {
    let onCode: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var status: AVAuthorizationStatus = AVCaptureDevice.authorizationStatus(for: .video)

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if status == .authorized {
                QRScannerRepresentable(onCode: onCode)
                    .ignoresSafeArea()
                viewfinder
            } else if status == .denied || status == .restricted {
                VStack(spacing: 14) {
                    Image(systemName: "camera.fill")
                        .font(.system(size: 32))
                        .foregroundStyle(Color.sEmber)
                    Text("Camera access is off")
                        .font(.system(size: 20, weight: .semibold, design: .rounded))
                        .foregroundStyle(.white)
                    Text("Allow Camera for Sollstice in iOS Settings to scan the pairing QR code. You can also close this screen and type the address and code by hand.")
                        .font(.system(size: 14.5))
                        .foregroundStyle(Color(white: 0.75))
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 28)
                    if let url = URL(string: UIApplication.openSettingsURLString) {
                        Link("Open iOS Settings", destination: url)
                            .buttonStyle(EmberButtonStyle(compact: true))
                    }
                }
            } else {
                ProgressView().tint(.white)
            }
            VStack {
                HStack {
                    Spacer()
                    Button {
                        dismiss()
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 15, weight: .bold))
                            .foregroundStyle(.white)
                            .frame(width: 38, height: 38)
                            .background(Circle().fill(Color.black.opacity(0.55)))
                    }
                    .accessibilityLabel("Close scanner")
                    .padding(18)
                }
                Spacer()
            }
        }
        .onAppear {
            status = AVCaptureDevice.authorizationStatus(for: .video)
            if status == .notDetermined {
                AVCaptureDevice.requestAccess(for: .video) { granted in
                    DispatchQueue.main.async {
                        status = granted ? .authorized : .denied
                    }
                }
            }
        }
    }

    private var viewfinder: some View {
        VStack(spacing: 18) {
            Spacer()
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .strokeBorder(Color.sEmber, style: StrokeStyle(lineWidth: 3, dash: [14, 8]))
                .frame(width: 250, height: 250)
                .overlay(
                    Image(systemName: "qrcode.viewfinder")
                        .font(.system(size: 34, weight: .light))
                        .foregroundStyle(.white.opacity(0.55))
                )
            Text("Point the camera at the QR code in Sollstice Desktop → Settings → Mobile Access")
                .font(.system(size: 14, weight: .medium))
                .foregroundStyle(.white)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 30)
            Spacer()
        }
    }
}

struct QRScannerRepresentable: UIViewControllerRepresentable {
    let onCode: (String) -> Void

    func makeUIViewController(context: Context) -> QRScannerController {
        let controller = QRScannerController()
        controller.onCode = onCode
        return controller
    }

    func updateUIViewController(_ uiViewController: QRScannerController, context: Context) {}
}

final class QRScannerController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    private let session = AVCaptureSession()
    private var previewLayer: AVCaptureVideoPreviewLayer?
    private var handled = false
    var onCode: ((String) -> Void)?

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        guard let device = AVCaptureDevice.default(for: .video),
              let input = try? AVCaptureDeviceInput(device: device) else { return }
        session.beginConfiguration()
        if session.canAddInput(input) { session.addInput(input) }
        let output = AVCaptureMetadataOutput()
        if session.canAddOutput(output) {
            session.addOutput(output)
            output.setMetadataObjectsDelegate(self, queue: .main)
            if output.availableMetadataObjectTypes.contains(.qr) {
                output.metadataObjectTypes = [.qr]
            }
        }
        session.commitConfiguration()
        let layer = AVCaptureVideoPreviewLayer(session: session)
        layer.videoGravity = .resizeAspectFill
        view.layer.addSublayer(layer)
        previewLayer = layer
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self, !self.session.isRunning else { return }
            self.session.startRunning()
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        previewLayer?.frame = view.bounds
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self, self.session.isRunning else { return }
            self.session.stopRunning()
        }
    }

    func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput metadataObjects: [AVMetadataObject], from connection: AVCaptureConnection) {
        guard !handled,
              let object = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
              object.type == .qr,
              let value = object.stringValue else { return }
        handled = true
        onCode?(value)
    }
}
