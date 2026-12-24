// Local speech capture for the Whisper engine.
//
// Microphone → mono 16 kHz PCM → energy VAD with a pre-roll buffer → WAV.
//
// Why this design:
//  * The whole utterance is recorded before the final transcription, so words
//    are never dropped between streaming chunks. A 500 ms pre-roll keeps the
//    first consonant and 240 ms of trailing silence keeps the last one.
//  * The browser's echo cancellation, noise suppression and automatic gain
//    control run first; the Silero VAD inside whisper.cpp filters again.
//  * While the speaker is talking, the audio so far is sent for a live preview
//    (partial) at most once a second; the final transcript always comes from
//    the complete audio.
//  * End of speech is detected after `silenceMs` of quiet (or `maxSeconds`),
//    hold-to-talk finishes when the key is released.

export type CaptureMode = "hold" | "toggle" | "continuous" | "button";
export type CaptureState = "listening" | "speech" | "finalizing";

export interface WhisperCaptureHandlers {
  /** Live preview text from the audio captured so far. */
  onPartial: (text: string) => void;
  /** Complete utterance as 16 kHz mono WAV (base64). Called at most once. */
  onFinal: (wavBase64: string, speechMs: number) => void;
  /** Capture ended without usable speech. Called at most once. */
  onNoSpeech: (reason: "silence" | "too_short" | "max") => void;
  onError: (message: string) => void;
  onState?: (state: CaptureState) => void;
  /** A specific mic was chosen but capture fell back to the Windows default. */
  onDeviceFallback?: () => void;
}

export interface WhisperCaptureOptions {
  mode: CaptureMode;
  silenceMs: number;
  maxSeconds: number;
  /** Partial transcription of the audio so far; resolves to text ("" if none). */
  transcribePartial: (wavBase64: string) => Promise<string>;
  /** Saved Windows microphone endpoint ID; empty follows the Windows default. */
  inputDeviceId?: string;
  /** Friendly Windows name for that microphone, used to match browser labels. */
  inputDeviceName?: string;
}

const TARGET_RATE = 16000;
const FRAME_MS = 20;
const FRAME_SAMPLES = (TARGET_RATE * FRAME_MS) / 1000; // 320
const PRE_ROLL_FRAMES = 25; // 500 ms
const PARTIAL_INTERVAL_MS = 900;
const PARTIAL_MIN_SPEECH_MS = 700;
const TRAILING_SILENCE_MS = 240;

/** Build a 16 kHz mono 16-bit PCM WAV file. */
export function encodeWav(samples: Int16Array): ArrayBuffer {
  const dataLength = samples.length * 2;
  const buffer = new ArrayBuffer(44 + dataLength);
  const view = new DataView(buffer);
  const writeString = (offset: number, text: string) => {
    for (let i = 0; i < text.length; i++) view.setUint8(offset + i, text.charCodeAt(i));
  };
  writeString(0, "RIFF");
  view.setUint32(4, 36 + dataLength, true);
  writeString(8, "WAVE");
  writeString(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, TARGET_RATE, true);
  view.setUint32(28, TARGET_RATE * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  writeString(36, "data");
  view.setUint32(40, dataLength, true);
  for (let i = 0; i < samples.length; i++) view.setInt16(44 + i * 2, samples[i], true);
  return buffer;
}

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

function concatFrames(frames: Float32Array[]): Int16Array {
  let total = 0;
  for (const f of frames) total += f.length;
  const out = new Int16Array(total);
  let offset = 0;
  for (const f of frames) {
    for (let i = 0; i < f.length; i++) {
      const s = Math.max(-1, Math.min(1, f[i]));
      out[offset + i] = s < 0 ? Math.round(s * 0x8000) : Math.round(s * 0x7fff);
    }
    offset += f.length;
  }
  return out;
}

function wavWithTail(frames: Float32Array[]): string {
  const speech = concatFrames(frames);
  const tailSamples = Math.round((TARGET_RATE * TRAILING_SILENCE_MS) / 1000);
  const withTail = new Int16Array(speech.length + tailSamples);
  withTail.set(speech, 0);
  return arrayBufferToBase64(encodeWav(withTail));
}

/**
 * Windowed-sinc low-pass filter (63 taps, Blackman window) used before
 * decimating the microphone stream to 16 kHz. Without it, energy above 8 kHz
 * (sibilants, hiss, room noise) folds back into the speech band as aliasing
 * and makes Whisper hear words less clearly.
 */
export function designLowPass(inputRate: number): Float32Array | null {
  if (inputRate <= 16500) return null;
  const taps = 63;
  const fc = 7200 / inputRate; // cutoff in cycles per input sample
  const half = (taps - 1) / 2;
  const coeffs = new Float32Array(taps);
  let sum = 0;
  for (let n = 0; n < taps; n++) {
    const m = n - half;
    const sinc = m === 0 ? 2 * fc : Math.sin(2 * Math.PI * fc * m) / (Math.PI * m);
    const w =
      0.42 -
      0.5 * Math.cos((2 * Math.PI * n) / (taps - 1)) +
      0.08 * Math.cos((4 * Math.PI * n) / (taps - 1));
    coeffs[n] = sinc * w;
    sum += coeffs[n];
  }
  for (let n = 0; n < taps; n++) coeffs[n] /= sum;
  return coeffs;
}

function frameRms(frame: Float32Array, length: number): number {
  let sum = 0;
  for (let i = 0; i < length; i++) sum += frame[i] * frame[i];
  return length > 0 ? Math.sqrt(sum / length) : 0;
}

export function microphoneErrorMessage(err: unknown): string {
  const name = (err as { name?: string } | null)?.name ?? "";
  const raw = err instanceof Error ? err.message : String(err ?? "");
  const text = `${name} ${raw}`;
  if (/NotAllowed|Permission|denied/i.test(text)) {
    return "Microphone access was denied. Allow the microphone for Sollstice in Windows Settings › Privacy & security › Microphone, then try again.";
  }
  if (/NotFound|DevicesNotFound|Requested device not found/i.test(text)) {
    return "No microphone was found. Connect a microphone or headset, then refresh the microphone list in Voice settings.";
  }
  if (/Overconstrained|ConstraintNotSatisfied/i.test(text)) {
    return "The selected microphone is not available. Sollstice will use the Windows default microphone instead.";
  }
  if (/NotReadable|TrackStart|Could not start audio source/i.test(text)) {
    return "The microphone is busy or unavailable. Close the app using it, or pick another microphone in Voice settings.";
  }
  if (/SecurityError/i.test(text)) {
    return "Microphone access is blocked by the system. Allow Sollstice to use the microphone in Windows Settings › Privacy & security › Microphone, then try again.";
  }
  return raw || "The microphone could not be started.";
}

function isPermissionError(err: unknown): boolean {
  const name = (err as { name?: string } | null)?.name ?? "";
  const raw = err instanceof Error ? err.message : String(err ?? "");
  return /NotAllowed|Permission|denied/i.test(`${name} ${raw}`);
}

/** Saved Windows microphone selection (Core Audio endpoint ID and friendly name). */
export interface MicrophoneSelection {
  deviceId?: string;
  deviceName?: string;
}

export interface OpenedMicrophone {
  stream: MediaStream;
  /** A specific mic was requested but the stream is the Windows default. */
  usedDefault: boolean;
  /** The open browser stream matches the requested microphone by label. */
  matchedSelected: boolean;
  /** Friendly label the browser reports for the open audio track. */
  label: string;
}

function stopMediaStream(stream: MediaStream | null) {
  try {
    stream?.getTracks().forEach((track) => track.stop());
  } catch {
    /* ignore */
  }
}

function normalizedLabel(label: string): string {
  return label.toLowerCase().replace(/\s+/g, " ").trim();
}

/**
 * Chromium/WebView2 label decoration on Windows: virtual "Default - " and
 * "Communications - " copies appear beside the real endpoint, and some USB
 * devices add a " (vvvv:pppp)" VID:PID suffix. Strip both so the Core Audio
 * friendly name can match the browser's audio-input label.
 */
function normalizedBrowserLabel(label: string): string {
  return normalizedLabel(
    label
      .replace(/^\s*(default|communications)\s*-\s*/i, "")
      .replace(/\s*\([0-9a-f]{4}:[0-9a-f]{4}\)\s*$/i, ""),
  );
}

async function findBrowserDeviceId(kind: "audioinput" | "audiooutput", deviceName: string): Promise<string | null> {
  const wanted = normalizedLabel(deviceName);
  if (!wanted || !navigator.mediaDevices?.enumerateDevices) return null;
  try {
    const devices = await navigator.mediaDevices.enumerateDevices();
    const matches = devices
      .filter((device) => device.kind === kind && device.deviceId)
      .map((device) => ({
        deviceId: device.deviceId,
        virtual: /^\s*(default|communications)\s*-\s*/i.test(device.label),
        key: normalizedBrowserLabel(device.label),
      }))
      .filter((device) => device.key === wanted);
    // Prefer the real endpoint over Chromium's virtual default/communications copies.
    return (matches.find((device) => !device.virtual) ?? matches[0])?.deviceId ?? null;
  } catch {
    return null;
  }
}

async function findBrowserInputId(deviceName: string): Promise<string | null> {
  return findBrowserDeviceId("audioinput", deviceName);
}

/**
 * Match a Windows Core Audio render endpoint friendly name (from the Rust
 * output list) to the browser's audio-output deviceId. The browser labels
 * outputs the same way as inputs, so the same normalisation applies. Returns
 * `null` when the device is gone or the browser cannot list it.
 */
export async function findBrowserOutputId(deviceName: string): Promise<string | null> {
  return findBrowserDeviceId("audiooutput", deviceName);
}

function streamDeviceId(stream: MediaStream): string {
  return stream.getAudioTracks()[0]?.getSettings().deviceId ?? "";
}

function openedMicrophone(stream: MediaStream, matchedSelected: boolean, usedDefault: boolean): OpenedMicrophone {
  return {
    stream,
    matchedSelected,
    usedDefault,
    label: stream.getAudioTracks()[0]?.label ?? "",
  };
}

/**
 * Open the microphone for browser capture: Local Whisper, cloud STT and the
 * Voice settings input test all use this helper. When Voice settings names a
 * specific Windows microphone, its friendly name is matched against browser
 * audio-input labels and that browser deviceId is requested. Before microphone
 * permission is granted, browser labels are empty, so a short default stream
 * primes permission first and the helper switches to the matching device.
 * A missing, unplugged, unmatched or unopenable chosen mic falls back to the
 * Windows default. Permission and no-device failures throw a clear message.
 */
export async function openMicrophone(
  audio: MediaTrackConstraints,
  selection: MicrophoneSelection = {},
): Promise<OpenedMicrophone> {
  if (!navigator.mediaDevices?.getUserMedia) {
    throw new Error("Microphone recording is not available in this window.");
  }
  const open = (browserDeviceId?: string | null) =>
    navigator.mediaDevices.getUserMedia({
      audio: browserDeviceId ? { ...audio, deviceId: { exact: browserDeviceId } } : audio,
    });
  const wantedId = (selection.deviceId ?? "").trim();
  const wantedName = (selection.deviceName ?? "").trim();
  if (!wantedId) {
    try {
      return openedMicrophone(await open(), false, false);
    } catch (err) {
      throw new Error(microphoneErrorMessage(err));
    }
  }

  // A saved mic is requested. Try its friendly name first when labels are available.
  let browserId = wantedName ? await findBrowserInputId(wantedName) : null;
  let exactFailed = false;
  if (browserId) {
    try {
      const stream = await open(browserId);
      return openedMicrophone(stream, true, false);
    } catch (err) {
      // Permission denial is a real error; other failures fall back to the default mic.
      if (isPermissionError(err)) throw new Error(microphoneErrorMessage(err));
      exactFailed = true;
    }
  }
  if (!wantedName) {
    // Saved endpoint is unknown or gone and has no friendly name: use the default.
    try {
      return openedMicrophone(await open(), false, true);
    } catch (err) {
      throw new Error(microphoneErrorMessage(err));
    }
  }

  // Open the default to obtain permission and populate labels.
  let prime: MediaStream | null = null;
  try {
    prime = await open();
    const fallbackStream = prime;
    if (exactFailed && browserId) return openedMicrophone(fallbackStream, false, true);
    if (!browserId) browserId = await findBrowserInputId(wantedName);
    if (!browserId) return openedMicrophone(fallbackStream, false, true);
    if (streamDeviceId(fallbackStream) === browserId) return openedMicrophone(fallbackStream, true, false);
    try {
      const exact = await open(browserId);
      stopMediaStream(fallbackStream);
      prime = null;
      return openedMicrophone(exact, true, false);
    } catch (err) {
      if (isPermissionError(err)) throw err;
      return openedMicrophone(fallbackStream, false, true);
    }
  } catch (err) {
    stopMediaStream(prime);
    throw new Error(microphoneErrorMessage(err));
  }
}

/**
 * One microphone capture session. Create with `WhisperCapture.start`; call
 * `finish()` to deliver the complete utterance now, or `cancel()` to discard it.
 */
export class WhisperCapture {
  private handlers: WhisperCaptureHandlers;
  private options: WhisperCaptureOptions;

  private stream: MediaStream | null = null;
  private context: AudioContext | null = null;
  private source: MediaStreamAudioSourceNode | null = null;
  private processor: ScriptProcessorNode | null = null;
  private sink: GainNode | null = null;

  private step: number; // input samples per output sample (native / 16000)
  private hasPrev = false;
  private prevSample = 0;
  private frac = 0;
  // Anti-aliasing filter state (null when the device already runs at 16 kHz).
  private fir: Float32Array | null = null;
  private firRing: Float32Array = new Float32Array(0);
  private firIndex = 0;

  private pending: number[] = []; // resampled samples waiting for a full frame
  private noiseFloor = 0.006;
  private threshold: number;
  private preRoll: Float32Array[] = [];
  private preRollAbs: boolean[] = []; // frame was above threshold
  private frames: Float32Array[] = [];
  private frameAbove: boolean[] = [];

  private speaking = false;
  private speechRun = 0;
  private silenceFrames = 0;
  private speechFrames = 0;
  private totalFrames = 0;
  private startedAt = 0;
  private lastPartialAt = 0;
  private partialInFlight = false;
  private speechChangedSincePartial = false;
  private finished = false;
  private closed = false;
  private state: CaptureState = "listening";

  private constructor(options: WhisperCaptureOptions, handlers: WhisperCaptureHandlers) {
    this.options = options;
    this.handlers = handlers;
    this.step = 3;
    this.threshold = 0.01;
  }

  static async start(
    options: WhisperCaptureOptions,
    handlers: WhisperCaptureHandlers,
  ): Promise<WhisperCapture> {
    const capture = new WhisperCapture(options, handlers);
    await capture.open();
    return capture;
  }

  get isSpeaking(): boolean {
    return this.speaking;
  }

  get capturedMs(): number {
    return Math.round(this.totalFrames * FRAME_MS);
  }

  private setState(next: CaptureState) {
    if (this.state === next || this.closed) return;
    this.state = next;
    this.handlers.onState?.(next);
  }

  private async open() {
    if (!navigator.mediaDevices?.getUserMedia) {
      throw new Error("Microphone recording is not available in this window.");
    }
    const Ctor =
      window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!Ctor) throw new Error("Audio capture is not available in this window.");

    const opened = await openMicrophone(
      { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
      { deviceId: this.options.inputDeviceId, deviceName: this.options.inputDeviceName },
    );
    const stream = opened.stream;
    if ((this.options.inputDeviceId ?? "").trim() && !opened.matchedSelected) {
      try {
        this.handlers.onDeviceFallback?.();
      } catch {
        /* fallback notice is best-effort */
      }
    }
    this.stream = stream;
    if (this.closed) {
      stream.getTracks().forEach((t) => t.stop());
      return;
    }
    try {
      const context = new Ctor();
      if (context.state === "suspended") await context.resume().catch(() => {});
      this.context = context;
      this.step = context.sampleRate / TARGET_RATE;
      this.fir = designLowPass(context.sampleRate);
      this.firRing = new Float32Array(this.fir ? this.fir.length : 0);
      this.firIndex = 0;
      this.noiseFloor = 0.006;
      this.threshold = 0.01;
      const source = context.createMediaStreamSource(stream);
      // 4096 samples per callback (about 85 ms at 48 kHz); small enough for a
      // responsive VAD and large enough to keep the main thread quiet.
      const processor = context.createScriptProcessor(4096, 1, 1);
      const sink = context.createGain();
      sink.gain.value = 0; // keep the graph alive without echoing the microphone
      source.connect(processor);
      processor.connect(sink);
      sink.connect(context.destination);
      processor.onaudioprocess = (event) => {
        if (this.closed) return;
        try {
          const input = event.inputBuffer.getChannelData(0);
          this.ingest(input);
        } catch (err) {
          this.fail(err instanceof Error ? err.message : "The microphone audio could not be processed.");
        }
      };
      this.source = source;
      this.processor = processor;
      this.sink = sink;
      this.startedAt = performance.now();
    } catch (err) {
      this.release();
      throw new Error(
        err instanceof Error ? err.message : "The microphone could not be opened for speech recognition.",
      );
    }
  }

  /** Stop delivering audio now: the complete utterance (or a final live preview). */
  finish() {
    if (this.finished || this.closed) return;
    if (this.speaking) {
      this.finalize("manual");
      return;
    }
    // Hold-to-talk release before the onset detector fired: if the pre-roll
    // holds any real sound, transcribe it instead of discarding the words.
    const frames = this.preRoll.slice();
    const above = this.preRollAbs.slice();
    const peak = frames.reduce((max, frame, i) => (above[i] ? Math.max(max, peakOfFrame(frame)) : max), 0);
    if (frames.length > 0 && peak > Math.max(this.noiseFloor * 1.8, 0.008)) {
      this.frames = frames.slice();
      this.frameAbove = above.slice();
      this.speechFrames = frames.length;
      this.finalize("manual");
      return;
    }
    this.finishWithoutSpeech("too_short");
  }

  /** Stop and throw the recording away. */
  cancel() {
    if (this.finished) return;
    this.finished = true;
    this.closed = true;
    this.release();
  }

  private fail(message: string) {
    if (this.finished) return;
    this.finished = true;
    this.closed = true;
    this.release();
    this.handlers.onError(message);
  }

  private release() {
    try {
      if (this.processor) {
        this.processor.onaudioprocess = null;
        this.processor.disconnect();
      }
      this.source?.disconnect();
      this.sink?.disconnect();
    } catch {
      /* ignore */
    }
    if (this.stream) {
      this.stream.getTracks().forEach((t) => t.stop());
      this.stream = null;
    }
    if (this.context) {
      void this.context.close().catch(() => {});
      this.context = null;
    }
    this.processor = null;
    this.source = null;
    this.sink = null;
  }

  /** One filtered sample: low-pass at the input rate so decimation cannot alias. */
  private lowPass(sample: number): number {
    const coeffs = this.fir;
    if (!coeffs) return sample;
    const n = coeffs.length;
    this.firRing[this.firIndex] = sample;
    let acc = 0;
    let idx = this.firIndex;
    for (let k = 0; k < n; k++) {
      acc += this.firRing[idx] * coeffs[k];
      idx -= 1;
      if (idx < 0) idx = n - 1;
    }
    this.firIndex += 1;
    if (this.firIndex >= n) this.firIndex = 0;
    return acc;
  }

  /** Resample native-rate Float32 audio to 16 kHz and feed the VAD. */
  private ingest(input: Float32Array) {
    const step = this.step;
    for (let i = 0; i < input.length; i++) {
      const cur = this.lowPass(input[i]);
      if (!this.hasPrev) {
        this.prevSample = cur;
        this.hasPrev = true;
        this.frac = 0;
        continue;
      }
      while (this.frac < 1) {
        this.pending.push(this.prevSample + (cur - this.prevSample) * this.frac);
        this.frac += step;
      }
      this.frac -= 1;
      this.prevSample = cur;
    }
    while (this.pending.length >= FRAME_SAMPLES) {
      const frame = new Float32Array(FRAME_SAMPLES);
      for (let i = 0; i < FRAME_SAMPLES; i++) frame[i] = this.pending[i];
      this.pending.splice(0, FRAME_SAMPLES);
      this.processFrame(frame);
      if (this.closed || this.finished) return;
    }
  }

  private processFrame(frame: Float32Array) {
    this.totalFrames += 1;
    const rms = frameRms(frame, frame.length);
    const above = rms >= this.threshold;

    if (!this.speaking) {
      // Adapt the noise floor while nobody is talking; cap it so steady loud
      // background noise can never raise the threshold above normal speech.
      if (!above) {
        this.noiseFloor = Math.min(0.09, this.noiseFloor * 0.94 + rms * 0.06);
      }
      this.threshold = Math.min(0.1, Math.max(0.009, this.noiseFloor * 2.5 + 0.005));
      this.preRoll.push(frame);
      this.preRollAbs.push(above);
      if (this.preRoll.length > PRE_ROLL_FRAMES) {
        this.preRoll.shift();
        this.preRollAbs.shift();
      }
      this.speechRun = above ? this.speechRun + 1 : 0;
      if (this.speechRun >= 2) {
        // Speech started: keep the pre-roll (up to 500 ms) so the first
        // syllable is not clipped.
        this.speaking = true;
        this.frames = this.preRoll.slice();
        this.frameAbove = this.preRollAbs.slice();
        this.preRoll = [];
        this.preRollAbs = [];
        this.silenceFrames = 0;
        this.speechFrames = Math.max(1, this.frames.length);
        this.lastPartialAt = performance.now();
        this.speechChangedSincePartial = true;
        this.setState("speech");
        return;
      }
      // No speech yet: stop listening after maxSeconds + 2 s of silence in
      // auto-stop modes so a capture can never hang forever.
      const elapsed = performance.now() - this.startedAt;
      if (this.options.mode !== "hold" && this.options.mode !== "button") {
        if (elapsed >= (this.options.maxSeconds + 2) * 1000) {
          this.finishWithoutSpeech("silence");
        }
      } else if (elapsed >= (this.options.maxSeconds + 6) * 1000) {
        this.finishWithoutSpeech("too_short");
      }
      return;
    }

    // Speaking.
    this.frames.push(frame);
    this.frameAbove.push(above);
    this.speechFrames += 1;
    this.speechChangedSincePartial = true;
    if (above) this.silenceFrames = 0;
    else this.silenceFrames += 1;
    const speechMs = this.speechFrames * FRAME_MS;
    const now = performance.now();

    if (speechMs >= this.options.maxSeconds * 1000) {
      this.finalize("max");
      return;
    }
    if (this.options.mode !== "hold" && this.silenceFrames * FRAME_MS >= this.options.silenceMs) {
      this.finalize("silence");
      return;
    }
    this.maybeSchedulePartial(now, speechMs);
  }

  private maybeSchedulePartial(now: number, speechMs: number) {
    if (this.partialInFlight || !this.speechChangedSincePartial) return;
    if (speechMs < PARTIAL_MIN_SPEECH_MS) return;
    if (now - this.lastPartialAt < PARTIAL_INTERVAL_MS) return;
    // Do not start a preview when the utterance is about to end.
    if (this.state === "finalizing") return;
    this.partialInFlight = true;
    this.lastPartialAt = now;
    this.speechChangedSincePartial = false;
    const wav = wavWithTail(this.frames);
    const runToken = ++this.partialToken;
    void this.options
      .transcribePartial(wav)
      .then((text) => {
        if (this.finished || this.closed || runToken !== this.partialToken) return;
        if (this.state === "speech") this.handlers.onPartial(text);
      })
      .catch(() => {
        /* previews are best-effort; the final transcript is authoritative */
      })
      .finally(() => {
        this.partialInFlight = false;
      });
  }

  private partialToken = 0;

  private finalize(reason: "silence" | "max" | "manual") {
    if (this.finished || this.closed) return;
    this.finished = true;
    this.setState("finalizing");
    // Stop the partial preview from overwriting the final text.
    this.partialToken += 1;
    const frames = this.frames.slice();
    const speechMs = this.speechFrames * FRAME_MS;
    this.closed = true;
    this.release();
    if (speechMs < 240 || frames.length === 0) {
      // Reaching the time limit always has speech; this is a too-short capture.
      this.handlers.onNoSpeech(reason === "max" ? "silence" : "too_short");
      return;
    }
    this.handlers.onFinal(wavWithTail(frames), speechMs);
  }

  private finishWithoutSpeech(reason: "silence" | "too_short" | "max") {
    if (this.finished || this.closed) return;
    this.finished = true;
    // Report the finalizing state before closing, otherwise `setState` ignores it.
    this.setState("finalizing");
    this.closed = true;
    this.release();
    this.handlers.onNoSpeech(reason);
  }
}

function peakOfFrame(frame: Float32Array): number {
  let peak = 0;
  for (let i = 0; i < frame.length; i++) {
    const v = Math.abs(frame[i]);
    if (v > peak) peak = v;
  }
  // Convert a peak amplitude into a rough RMS-like value for the release check.
  return peak * 0.35;
}
