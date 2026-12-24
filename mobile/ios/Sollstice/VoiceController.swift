import AVFoundation
import Foundation
import Speech

/// Optional voice input and spoken replies on the iPhone.
/// Speech recognition feeds the same Chat pipeline as typing; all AI inference
/// stays on the PC. The microphone is active only between startListening() and
/// stopListening()/cancel, and the UI shows a clear "Listening" indicator.
@MainActor
final class VoiceController: NSObject, ObservableObject {
    @Published var isListening = false
    @Published var transcript = ""
    @Published var errorMessage: String?
    @Published var isSpeaking = false
    @Published var speechAuthorized = false
    @Published var micAuthorized = false
    @Published var permissionChecked = false

    /// When true, listening resumes after a spoken reply finishes.
    var continuousMode = false
    var onFinalTranscript: ((String) -> Void)?

    private let recognizer = SFSpeechRecognizer(locale: Locale(identifier: "en-US"))
    private let audioEngine = AVAudioEngine()
    private let synthesizer = AVSpeechSynthesizer()
    private var recognitionRequest: SFSpeechAudioBufferRecognitionRequest?
    private var recognitionTask: SFSpeechRecognitionTask?
    private var hasInputTap = false
    private var wantsListening = false
    private var resumeAfterSpeech = false

    override init() {
        super.init()
        recognizer?.delegate = self
        synthesizer.delegate = self
    }

    // MARK: - Permissions

    func refreshPermissions() async {
        let speech = await withCheckedContinuation { (continuation: CheckedContinuation<SFSpeechRecognizerAuthorizationStatus, Never>) in
            SFSpeechRecognizer.requestAuthorization { status in
                continuation.resume(returning: status)
            }
        }
        let mic: Bool
        if #available(iOS 17.0, *) {
            mic = AVAudioApplication.shared.recordPermission == .granted
        } else {
            mic = AVAudioSession.sharedInstance().recordPermission == .granted
        }
        speechAuthorized = speech == .authorized
        micAuthorized = mic
        permissionChecked = true
    }

    /// Asks for speech recognition and microphone access from Settings.
    func requestPermissions() async {
        await refreshPermissions()
        if !micAuthorized {
            _ = await requestMicPermission()
        }
        await refreshPermissions()
    }

    private func requestMicPermission() async -> Bool {
        let granted = await withCheckedContinuation { (continuation: CheckedContinuation<Bool, Never>) in
            if #available(iOS 17.0, *) {
                AVAudioApplication.requestRecordPermission { ok in
                    continuation.resume(returning: ok)
                }
            } else {
                AVAudioSession.sharedInstance().requestRecordPermission { ok in
                    continuation.resume(returning: ok)
                }
            }
        }
        micAuthorized = granted
        return granted
    }

    // MARK: - Speech to text

    func toggleListening() {
        if isListening {
            stopListening(cancelled: false)
        } else {
            startListening()
        }
    }

    func startListening() {
        guard !isListening else { return }
        errorMessage = nil
        Task { await beginListening() }
    }

    private func beginListening() async {
        stopSpeaking()
        await refreshPermissions()
        if !speechAuthorized {
            let speech = await withCheckedContinuation { (continuation: CheckedContinuation<SFSpeechRecognizerAuthorizationStatus, Never>) in
                SFSpeechRecognizer.requestAuthorization { status in continuation.resume(returning: status) }
            }
            speechAuthorized = speech == .authorized
        }
        guard speechAuthorized else {
            errorMessage = "Speech recognition is off. Enable Speech Recognition for Sollstice in iOS Settings."
            return
        }
        var micOK = micAuthorized
        if !micOK {
            micOK = await requestMicPermission()
        }
        guard micOK else {
            errorMessage = "Microphone access is off. Enable it for Sollstice in iOS Settings → Privacy & Security → Microphone."
            return
        }
        guard let recognizer, recognizer.isAvailable else {
            errorMessage = "Speech recognition is not available right now. Try again in a moment."
            return
        }
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playAndRecord, mode: .measurement, options: [.duckOthers, .defaultToSpeaker])
            try session.setActive(true, options: .notifyOthersOnDeactivation)

            let request = SFSpeechAudioBufferRecognitionRequest()
            request.shouldReportPartialResults = true
            request.taskHint = .dictation
            if recognizer.supportsOnDeviceRecognition {
                request.requiresOnDeviceRecognition = true
            }
            recognitionRequest = request
            transcript = ""

            let input = audioEngine.inputNode
            let format = input.outputFormat(forBus: 0)
            if hasInputTap {
                input.removeTap(onBus: 0)
                hasInputTap = false
            }
            input.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
                request.append(buffer)
            }
            hasInputTap = true

            audioEngine.prepare()
            try audioEngine.start()
            wantsListening = true
            isListening = true

            recognitionTask = recognizer.recognitionTask(with: request) { [weak self] result, error in
                let text = result?.bestTranscription.formattedString
                let isFinal = result?.isFinal ?? false
                let failed = error != nil
                DispatchQueue.main.async {
                    guard let self, self.isListening else { return }
                    if let text { self.transcript = text }
                    if isFinal || failed {
                        self.stopListening(cancelled: false)
                    }
                }
            }
        } catch {
            cleanupAudio()
            isListening = false
            wantsListening = false
            errorMessage = "Could not start the microphone: \(error.localizedDescription)"
        }
    }

    /// Stops the microphone. When `cancelled` is false the recognised text is
    /// passed to `onFinalTranscript` once.
    func stopListening(cancelled: Bool) {
        guard isListening || wantsListening else { return }
        let text = transcript.trimmingCharacters(in: .whitespacesAndNewlines)
        isListening = false
        wantsListening = false
        cleanupAudio()
        if cancelled {
            transcript = ""
            return
        }
        if text.isEmpty {
            errorMessage = "I did not catch that. Tap the microphone and try again."
        } else {
            onFinalTranscript?(text)
        }
    }

    private func cleanupAudio() {
        if audioEngine.isRunning {
            audioEngine.stop()
        }
        if hasInputTap {
            audioEngine.inputNode.removeTap(onBus: 0)
            hasInputTap = false
        }
        recognitionRequest?.endAudio()
        recognitionTask?.cancel()
        recognitionTask = nil
        recognitionRequest = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    // MARK: - Text to speech

    func speak(_ text: String, allowResume: Bool = false) {
        let clean = Self.speechText(from: text)
        guard !clean.isEmpty else { return }
        stopSpeaking()
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playback, mode: .spokenAudio, options: [.duckOthers])
            try session.setActive(true)
        } catch {
            // Speech can still work if the session category change fails.
        }
        let utterance = AVSpeechUtterance(string: String(clean.prefix(1600)))
        utterance.voice = AVSpeechSynthesisVoice(language: Locale.preferredLanguages.first ?? "en-US")
        utterance.rate = AVSpeechUtteranceDefaultSpeechRate * 0.96
        utterance.pitchMultiplier = 1.0
        resumeAfterSpeech = allowResume && continuousMode
        synthesizer.speak(utterance)
        isSpeaking = true
    }

    func stopSpeaking() {
        resumeAfterSpeech = false
        if synthesizer.isSpeaking {
            synthesizer.stopSpeaking(at: .immediate)
        }
        if isSpeaking { isSpeaking = false }
    }

    static func speechText(from markdown: String) -> String {
        var text = markdown
        // Replace fenced code blocks with a short spoken note.
        if let regex = try? NSRegularExpression(pattern: "```[\\s\\S]*?```", options: []) {
            text = regex.stringByReplacingMatches(in: text, range: NSRange(text.startIndex..., in: text), withTemplate: " Code block. ")
        }
        text = text.replacingOccurrences(of: "`", with: "")
        text = text.replacingOccurrences(of: "**", with: "")
        text = text.replacingOccurrences(of: "__", with: "")
        text = text.replacingOccurrences(of: "###", with: "")
        text = text.replacingOccurrences(of: "##", with: "")
        text = text.replacingOccurrences(of: "#", with: "")
        if let linkRegex = try? NSRegularExpression(pattern: "\\[([^\\]]+)\\]\\([^\\)]+\\)", options: []) {
            text = linkRegex.stringByReplacingMatches(in: text, range: NSRange(text.startIndex..., in: text), withTemplate: "$1")
        }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

extension VoiceController: SFSpeechRecognizerDelegate {
    nonisolated func speechRecognizer(_ speechRecognizer: SFSpeechRecognizer, availabilityDidChange available: Bool) {}
}

extension VoiceController: AVSpeechSynthesizerDelegate {
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        Task { @MainActor [weak self] in
            guard let self else { return }
            self.isSpeaking = false
            if self.resumeAfterSpeech && self.continuousMode {
                self.resumeAfterSpeech = false
                self.startListening()
            }
        }
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        Task { @MainActor [weak self] in
            self?.isSpeaking = false
        }
    }
}
