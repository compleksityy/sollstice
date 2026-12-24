param(
  [Parameter(Mandatory = $true)][string]$Mode,
  [string]$OutFile = "",
  [string]$TextFile = "",
  [string]$VoiceName = "",
  [int]$Rate = 0,
  [int]$Volume = 100,
  [int]$Seconds = 6,
  [string]$Culture = ""
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

function Write-Json($Object) {
  $Object | ConvertTo-Json -Compress -Depth 6
}

if ($Mode -eq "stream") {
  # Long-lived recogniser process. A small C# class (hosted by PowerShell so
  # System.Speech is available without a compiler toolchain) reads START / STOP
  # / CANCEL / WAV / QUIT commands from stdin and writes JSON lines to stdout.
  # It emits "partial" hypotheses while speaking so the island can show live
  # transcription, then one "final" (or "empty"/"error") followed by "idle".
  $source = @'
using System;
using System.Globalization;
using System.IO;
using System.Speech.Recognition;
using System.Text;
using System.Threading;

namespace SollsticeAudio
{
    public static class StreamRecognizer
    {
        static readonly object gate = new object();
        static SpeechRecognitionEngine engine;
        static bool active = false;
        static bool finalSent = false;
        static bool stopRequested = false;
        static bool cancelled = false;
        static string lastPartial = "";
        static float minConfidence = 0f;
        static int silenceMs = 700;
        static float maxSeconds = 15f;
        static Timer hardTimer;
        static TextWriter output;

        static string Esc(string s)
        {
            if (s == null) return "";
            StringBuilder b = new StringBuilder();
            foreach (char c in s)
            {
                switch (c)
                {
                    case '\\': b.Append("\\\\"); break;
                    case '"': b.Append("\\\""); break;
                    case '\n': b.Append("\\n"); break;
                    case '\r': b.Append("\\r"); break;
                    case '\t': b.Append("\\t"); break;
                    default:
                        if (c < 32) b.Append("\\u").Append(((int)c).ToString("x4"));
                        else b.Append(c);
                        break;
                }
            }
            return b.ToString();
        }

        static void Emit(string json)
        {
            lock (gate)
            {
                if (output != null)
                {
                    output.WriteLine(json);
                    output.Flush();
                }
            }
        }

        static void EmitError(string message)
        {
            Emit("{\"type\":\"error\",\"error\":\"" + Esc(message) + "\"}");
        }

        static void EnsureEngine()
        {
            if (engine != null) return;
            var recognizers = SpeechRecognitionEngine.InstalledRecognizers();
            if (recognizers == null || recognizers.Count == 0)
            {
                throw new Exception("No Windows speech recognizer is installed. Add a speech language in Windows Settings > Time and language > Speech.");
            }
            engine = new SpeechRecognitionEngine(recognizers[0]);
            engine.LoadGrammar(new DictationGrammar());
            engine.SpeechHypothesized += OnHypothesized;
            engine.SpeechRecognized += OnRecognized;
            engine.SpeechRecognitionRejected += OnRejected;
            engine.RecognizeCompleted += OnCompleted;
        }

        static void OnHypothesized(object sender, SpeechHypothesizedEventArgs e)
        {
            bool send = false;
            string text = "";
            lock (gate)
            {
                if (!active || finalSent) return;
                try { text = e.Result.Text; } catch { return; }
                if (string.IsNullOrEmpty(text) || text == lastPartial) return;
                lastPartial = text;
                send = true;
            }
            if (send) Emit("{\"type\":\"partial\",\"text\":\"" + Esc(text) + "\"}");
        }

        static void OnRecognized(object sender, SpeechRecognizedEventArgs e)
        {
            bool accepted = false;
            bool low = false;
            string text = "";
            float conf = 0f;
            lock (gate)
            {
                if (!active || finalSent) return;
                finalSent = true;
                try
                {
                    text = (e.Result.Text ?? "").Trim();
                    conf = e.Result.Confidence;
                }
                catch { text = ""; }
                accepted = text.Length > 0 && conf >= minConfidence;
                low = text.Length > 0 && conf < minConfidence;
            }
            if (accepted)
            {
                Emit("{\"type\":\"final\",\"text\":\"" + Esc(text) + "\",\"confidence\":" + conf.ToString("0.###", CultureInfo.InvariantCulture) + "}");
            }
            else if (low)
            {
                Emit("{\"type\":\"empty\",\"lowConfidence\":true,\"error\":\"Speech was recognised but the confidence was below your threshold. Speak a little closer to the microphone, or lower the recognition confidence in Voice settings.\"}");
            }
            else
            {
                Emit("{\"type\":\"empty\",\"error\":\"No speech was recognised. Check your microphone and try again.\"}");
            }
        }

        static void OnRejected(object sender, SpeechRecognitionRejectedEventArgs e)
        {
            lock (gate)
            {
                if (!active || finalSent) return;
                finalSent = true;
            }
            Emit("{\"type\":\"empty\",\"error\":\"No speech was recognised. Check your microphone and try again.\"}");
        }

        static void OnCompleted(object sender, RecognizeCompletedEventArgs e)
        {
            bool emitEmpty = false;
            string lowMessage = "";
            lock (gate)
            {
                if (!active) return;
                active = false;
                if (hardTimer != null) { hardTimer.Dispose(); hardTimer = null; }
                if (!finalSent)
                {
                    if (!string.IsNullOrEmpty(lastPartial))
                    {
                        // The engine stopped (timeout) with a hypothesis in hand.
                        finalSent = true;
                        Emit("{\"type\":\"final\",\"text\":\"" + Esc(lastPartial) + "\",\"provisional\":true}");
                    }
                    else if (!stopRequested && !cancelled)
                    {
                        emitEmpty = true;
                    }
                }
            }
            if (emitEmpty)
            {
                string detail = "No speech was recognised. Check your microphone and try again.";
                if (e != null && e.Error != null) detail = e.Error.Message;
                if (lowMessage.Length > 0) detail = lowMessage;
                Emit("{\"type\":\"empty\",\"error\":\"" + Esc(detail) + "\"}");
            }
            Emit("{\"type\":\"idle\"}");
        }

        static void HardTimeout(object state)
        {
            bool sendFinal = false;
            bool sendEmpty = false;
            string text = "";
            SpeechRecognitionEngine eng = null;
            lock (gate)
            {
                if (!active || finalSent) return;
                finalSent = true;
                if (!string.IsNullOrEmpty(lastPartial))
                {
                    text = lastPartial;
                    sendFinal = true;
                }
                else
                {
                    sendEmpty = true;
                }
                eng = engine;
            }
            if (sendFinal)
            {
                Emit("{\"type\":\"final\",\"text\":\"" + Esc(text) + "\",\"provisional\":true}");
            }
            else if (sendEmpty)
            {
                Emit("{\"type\":\"empty\",\"error\":\"No speech was recognised before the time limit. Tap the microphone and try again.\"}");
            }
            try { if (eng != null) eng.RecognizeAsyncCancel(); } catch { }
        }

        static bool Start(bool fromWav, string wavPath, float maxSec, int silence, float confidence)
        {
            lock (gate)
            {
                if (active)
                {
                    EmitError("The recogniser is already listening.");
                    return false;
                }
                minConfidence = confidence;
                silenceMs = silence;
                maxSeconds = maxSec;
                finalSent = false;
                stopRequested = false;
                cancelled = false;
                lastPartial = "";
            }
            try
            {
                EnsureEngine();
                if (fromWav) engine.SetInputToWaveFile(wavPath);
                else engine.SetInputToDefaultAudioDevice();
                engine.InitialSilenceTimeout = TimeSpan.FromSeconds(Math.Max(1, maxSec));
                engine.BabbleTimeout = TimeSpan.FromSeconds(Math.Max(1, maxSec));
                engine.EndSilenceTimeout = TimeSpan.FromMilliseconds(silence);
                engine.EndSilenceTimeoutAmbiguous = TimeSpan.FromMilliseconds(silence + 250);
                lock (gate)
                {
                    active = true;
                    int ms = (int)(maxSec * 1000f) + 1200;
                    hardTimer = new Timer(HardTimeout, null, ms, Timeout.Infinite);
                }
                engine.RecognizeAsync(RecognizeMode.Single);
                return true;
            }
            catch (Exception ex)
            {
                lock (gate)
                {
                    active = false;
                    if (hardTimer != null) { hardTimer.Dispose(); hardTimer = null; }
                }
                string msg = ex.Message ?? "The recogniser could not start.";
                if (msg.IndexOf("audio", StringComparison.OrdinalIgnoreCase) >= 0 ||
                    msg.IndexOf("microphone", StringComparison.OrdinalIgnoreCase) >= 0 ||
                    msg.IndexOf("0x80045509", StringComparison.OrdinalIgnoreCase) >= 0 ||
                    msg.IndexOf("access is denied", StringComparison.OrdinalIgnoreCase) >= 0)
                {
                    msg = "The microphone is not available. Check that a microphone is connected and that Sollstice is allowed to use it in Windows Settings > Privacy & security > Microphone. (" + msg + ")";
                }
                EmitError(msg);
                Emit("{\"type\":\"idle\"}");
                return false;
            }
        }

        static void StopUtterance()
        {
            lock (gate) { stopRequested = true; }
            // Give the engine a short moment to finish the final hypothesis.
            for (int i = 0; i < 40; i++)
            {
                lock (gate)
                {
                    if (!active || finalSent) break;
                }
                Thread.Sleep(10);
            }
            bool sendFinal = false;
            bool sendEmpty = false;
            string text = "";
            SpeechRecognitionEngine eng = null;
            lock (gate)
            {
                if (!active || finalSent) return;
                finalSent = true;
                if (!string.IsNullOrEmpty(lastPartial))
                {
                    text = lastPartial;
                    sendFinal = true;
                }
                else
                {
                    sendEmpty = true;
                }
                eng = engine;
            }
            if (sendFinal) Emit("{\"type\":\"final\",\"text\":\"" + Esc(text) + "\",\"provisional\":true}");
            else if (sendEmpty) Emit("{\"type\":\"empty\",\"error\":\"No speech was recognised. Hold the keys while you speak, then release.\"}");
            try { if (eng != null) eng.RecognizeAsyncCancel(); } catch { }
        }

        static void CancelUtterance()
        {
            SpeechRecognitionEngine eng = null;
            lock (gate)
            {
                if (!active) return;
                cancelled = true;
                stopRequested = true;
                finalSent = true;
                active = false;
                if (hardTimer != null) { hardTimer.Dispose(); hardTimer = null; }
                eng = engine;
            }
            try { if (eng != null) eng.RecognizeAsyncCancel(); } catch { }
            Emit("{\"type\":\"idle\"}");
        }

        public static void Run()
        {
            Console.InputEncoding = new UTF8Encoding(false);
            Console.OutputEncoding = new UTF8Encoding(false);
            lock (gate) { output = Console.Out; }
            Emit("{\"type\":\"ready\"}");
            string line;
            while ((line = Console.In.ReadLine()) != null)
            {
                line = line.Trim();
                if (line.Length == 0) continue;
                if (line == "QUIT") break;
                if (line == "STOP") { StopUtterance(); continue; }
                if (line == "CANCEL") { CancelUtterance(); continue; }
                string[] parts = line.Split(' ');
                try
                {
                    if (parts[0] == "START" && parts.Length >= 4)
                    {
                        float maxSec = float.Parse(parts[1], CultureInfo.InvariantCulture);
                        int silence = int.Parse(parts[2], CultureInfo.InvariantCulture);
                        float conf = float.Parse(parts[3], CultureInfo.InvariantCulture);
                        Start(false, "", maxSec, silence, conf);
                    }
                    else if (parts[0] == "WAV" && parts.Length >= 5)
                    {
                        // Test hook: recognise a WAV file instead of the microphone.
                        float maxSec = float.Parse(parts[2], CultureInfo.InvariantCulture);
                        int silence = int.Parse(parts[3], CultureInfo.InvariantCulture);
                        float conf = float.Parse(parts[4], CultureInfo.InvariantCulture);
                        Start(true, parts[1], maxSec, silence, conf);
                    }
                    else
                    {
                        EmitError("Unknown command.");
                    }
                }
                catch (Exception ex)
                {
                    EmitError("The speech helper could not run the last command: " + ex.Message);
                    Emit("{\"type\":\"idle\"}");
                }
            }
            CancelUtterance();
            try { if (engine != null) { engine.Dispose(); engine = null; } } catch { }
        }
    }
}
'@
  Add-Type -TypeDefinition $source -ReferencedAssemblies "System.Speech"
  [SollsticeAudio.StreamRecognizer]::Run()
  exit 0
}

if ($Mode -eq "voices") {
  Add-Type -AssemblyName System.Speech
  $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
  try {
    $list = @()
    foreach ($v in $synth.GetInstalledVoices()) {
      if ($v.Enabled) {
        $list += @{
          name    = $v.VoiceInfo.Name
          culture = $v.VoiceInfo.Culture.Name
          gender  = $v.VoiceInfo.Gender.ToString()
        }
      }
    }
    Write-Json @{ ok = $true; voices = @($list) }
  } finally {
    $synth.Dispose()
  }
  exit 0
}

if ($Mode -eq "tts") {
  Add-Type -AssemblyName System.Speech
  $text = [System.IO.File]::ReadAllText($TextFile, [System.Text.Encoding]::UTF8)
  $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
  try {
    if ($VoiceName -ne "") {
      try { $synth.SelectVoice($VoiceName) } catch { }
    }
    $synth.Rate = [Math]::Max(-10, [Math]::Min(10, $Rate))
    $synth.Volume = [Math]::Max(0, [Math]::Min(100, $Volume))
    $synth.SetOutputToWaveFile($OutFile)
    $synth.Speak($text)
  } finally {
    $synth.Dispose()
  }
  Write-Json @{ ok = $true }
  exit 0
}

if ($Mode -eq "stt") {
  Add-Type -AssemblyName System.Speech
  $engine = $null
  try {
    if ($Culture -ne "") {
      $ri = [System.Speech.Recognition.SpeechRecognitionEngine]::InstalledRecognizers() | Where-Object { $_.Culture.Name -eq $Culture } | Select-Object -First 1
      if ($ri) { $engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine -ArgumentList $ri }
    }
    if (-not $engine) {
      try { $engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine } catch { }
    }
    if (-not $engine) {
      $ri = [System.Speech.Recognition.SpeechRecognitionEngine]::InstalledRecognizers() | Select-Object -First 1
      if ($ri) { $engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine -ArgumentList $ri }
    }
    if (-not $engine) {
      Write-Json @{ ok = $false; text = ""; error = "No Windows speech recognizer is installed. Add a speech language in Windows Settings > Time and language > Speech." }
      exit 0
    }
    $engine.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar))
    $engine.SetInputToDefaultAudioDevice()
    $engine.InitialSilenceTimeout = [TimeSpan]::FromSeconds(2)
    $engine.BabbleTimeout = [TimeSpan]::FromSeconds(0)
    $engine.EndSilenceTimeout = [TimeSpan]::FromMilliseconds(600)
    $engine.EndSilenceTimeoutAmbiguous = [TimeSpan]::FromMilliseconds(800)
    $wait = [TimeSpan]::FromSeconds([Math]::Max(2, [Math]::Min(30, $Seconds)))
    $result = $engine.Recognize($wait)
    if ($result) {
      Write-Json @{ ok = $true; text = $result.Text; confidence = [Math]::Round($result.Confidence, 3) }
    } else {
      Write-Json @{ ok = $false; text = ""; error = "No speech was recognised. Check your microphone and try again." }
    }
  } catch {
    Write-Json @{ ok = $false; text = ""; error = $_.Exception.Message }
  } finally {
    if ($engine) { try { $engine.Dispose() } catch { } }
  }
  exit 0
}

Write-Json @{ ok = $false; error = "Unknown voice mode." }
exit 0
