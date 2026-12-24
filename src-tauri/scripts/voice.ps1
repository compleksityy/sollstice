param(
  [Parameter(Mandatory = $true)][string]$Mode,
  [string]$OutFile = "",
  [string]$TextFile = "",
  [string]$VoiceName = "",
  [int]$Rate = 0,
  [int]$Volume = 100,
  [int]$Seconds = 6,
  [string]$Culture = "",
  [string]$DeviceId = ""
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

function Write-Json($Object) {
  $Object | ConvertTo-Json -Compress -Depth 6
}

if ($Mode -eq "stream" -or $Mode -eq "stt" -or $Mode -eq "mics" -or $Mode -eq "miccheck") {
  # Shared audio helper (hosted by PowerShell so System.Speech and WinMM are
  # available without a compiler toolchain). The same C# source is compiled
  # for the warm Windows recogniser, single-shot recognition and device listing.
  $source = @'
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Speech.AudioFormat;
using System.Speech.Recognition;
using System.Text;
using System.Threading;

namespace SollsticeAudio
{
    public class AudioDeviceEntry
    {
        public string Id { get; set; }
        public string Name { get; set; }
        public bool IsDefault { get; set; }
    }

    public class MicProbeResult
    {
        public bool Ok { get; set; }
        public string Error { get; set; }
        public string Name { get; set; }
        public int WaveIndex { get; set; }
        public int Bytes { get; set; }
        public int Callbacks { get; set; }
        public double Peak { get; set; }
        public double Rms { get; set; }
        public string Format { get; set; }
        public int RearmErrors { get; set; }
    }

    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    internal class MMDeviceEnumeratorComObject { }

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMMDeviceEnumerator
    {
        [PreserveSig] int EnumAudioEndpoints(int dataFlow, int stateMask, out IMMDeviceCollection devices);
        [PreserveSig] int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice device);
        [PreserveSig] int GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id, out IMMDevice device);
        [PreserveSig] int RegisterEndpointNotificationCallback(IntPtr client);
        [PreserveSig] int UnregisterEndpointNotificationCallback(IntPtr client);
    }

    [ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMMDeviceCollection
    {
        [PreserveSig] int GetCount(out uint count);
        [PreserveSig] int Item(uint index, out IMMDevice device);
    }

    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMMDevice
    {
        [PreserveSig] int Activate(ref Guid iid, int clsCtx, IntPtr activationParams, [MarshalAs(UnmanagedType.IUnknown)] out object iface);
        [PreserveSig] int OpenPropertyStore(int access, out IPropertyStore store);
        [PreserveSig] int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
        [PreserveSig] int GetState(out int state);
    }

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IPropertyStore
    {
        [PreserveSig] int GetCount(out uint count);
        [PreserveSig] int GetAt(uint index, out PROPERTYKEY key);
        [PreserveSig] int GetValue(ref PROPERTYKEY key, out PROPVARIANT value);
        [PreserveSig] int SetValue(ref PROPERTYKEY key, ref PROPVARIANT value);
        [PreserveSig] int Commit();
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct PROPERTYKEY { public Guid fmtid; public uint pid; }

    [StructLayout(LayoutKind.Sequential)]
    internal struct PROPVARIANT
    {
        public ushort vt;
        public ushort reserved1;
        public ushort reserved2;
        public ushort reserved3;
        public IntPtr ptr;
        public IntPtr ptr2;
    }

    public static class AudioDevices
    {
        public static string DefaultId { get; private set; }

        [DllImport("ole32.dll")]
        private static extern int PropVariantClear(ref PROPVARIANT value);

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct WAVEINCAPS
        {
            public ushort wMid;
            public ushort wPid;
            public uint vDriverVersion;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string szPname;
            public uint dwFormats;
            public ushort wChannels;
            public ushort wReserved1;
        }

        [DllImport("winmm.dll")]
        private static extern uint waveInGetNumDevs();
        [DllImport("winmm.dll", CharSet = CharSet.Unicode)]
        private static extern uint waveInGetDevCaps(UIntPtr uDeviceID, out WAVEINCAPS caps, uint cbCaps);

        private static string FriendlyName(IMMDevice device)
        {
            IPropertyStore store;
            if (device.OpenPropertyStore(0, out store) != 0 || store == null) return "";
            try
            {
                PROPERTYKEY key = new PROPERTYKEY();
                key.fmtid = new Guid("a45c254e-df1c-4efd-8020-67d146a850e0");
                key.pid = 14;
                PROPVARIANT value;
                if (store.GetValue(ref key, out value) != 0) return "";
                try
                {
                    if (value.vt == 31 && value.ptr != IntPtr.Zero) return Marshal.PtrToStringUni(value.ptr);
                    if (value.vt == 8 && value.ptr != IntPtr.Zero) return Marshal.PtrToStringBSTR(value.ptr);
                    return "";
                }
                finally { PropVariantClear(ref value); }
            }
            finally { Marshal.ReleaseComObject(store); }
        }

        private static List<KeyValuePair<string, string>> ActiveEndpoints(out string defaultId)
        {
            defaultId = null;
            List<KeyValuePair<string, string>> found = new List<KeyValuePair<string, string>>();
            IMMDeviceEnumerator enumerator = (IMMDeviceEnumerator)new MMDeviceEnumeratorComObject();
            try
            {
                IMMDevice defaultDevice;
                if (enumerator.GetDefaultAudioEndpoint(1, 0, out defaultDevice) == 0 && defaultDevice != null)
                {
                    try
                    {
                        string id;
                        if (defaultDevice.GetId(out id) == 0) defaultId = id;
                    }
                    finally { Marshal.ReleaseComObject(defaultDevice); }
                }
                IMMDeviceCollection collection;
                if (enumerator.EnumAudioEndpoints(1, 1, out collection) == 0 && collection != null)
                {
                    try
                    {
                        uint count;
                        if (collection.GetCount(out count) == 0)
                        {
                            for (uint i = 0; i < count; i++)
                            {
                                IMMDevice device;
                                if (collection.Item(i, out device) != 0 || device == null) continue;
                                try
                                {
                                    int state;
                                    if (device.GetState(out state) == 0 && state != 1) continue;
                                    string id;
                                    if (device.GetId(out id) != 0 || string.IsNullOrEmpty(id)) continue;
                                    string name = FriendlyName(device);
                                    if (string.IsNullOrEmpty(name)) name = "Microphone";
                                    found.Add(new KeyValuePair<string, string>(id, name));
                                }
                                finally { Marshal.ReleaseComObject(device); }
                            }
                        }
                    }
                    finally { Marshal.ReleaseComObject(collection); }
                }
            }
            finally { Marshal.ReleaseComObject(enumerator); }
            return found;
        }

        public static AudioDeviceEntry[] List()
        {
            string defaultId;
            List<KeyValuePair<string, string>> endpoints = ActiveEndpoints(out defaultId);
            DefaultId = defaultId;
            List<AudioDeviceEntry> list = new List<AudioDeviceEntry>();
            foreach (KeyValuePair<string, string> endpoint in endpoints)
            {
                AudioDeviceEntry entry = new AudioDeviceEntry();
                entry.Id = endpoint.Key;
                entry.Name = endpoint.Value;
                entry.IsDefault = defaultId != null && string.Equals(endpoint.Key, defaultId, StringComparison.OrdinalIgnoreCase);
                list.Add(entry);
            }
            list.Sort(delegate(AudioDeviceEntry a, AudioDeviceEntry b)
            {
                if (a.IsDefault != b.IsDefault) return a.IsDefault ? -1 : 1;
                return string.Compare(a.Name, b.Name, StringComparison.OrdinalIgnoreCase);
            });
            return list.ToArray();
        }

        private static string Normalise(string text)
        {
            return (text ?? "").Trim().ToLowerInvariant();
        }

        // WinMM enumerates the same physical inputs as Core Audio, but its names
        // can be cut at 31 characters and it has no stable endpoint ids. Match
        // the Core Audio endpoint's full friendly name to the closest WinMM name.
        public static int ResolveWaveInIndex(string endpointId, out string friendlyName)
        {
            friendlyName = null;
            if (string.IsNullOrEmpty(endpointId)) return -1;
            string defaultId;
            List<KeyValuePair<string, string>> endpoints = ActiveEndpoints(out defaultId);
            string target = null;
            foreach (KeyValuePair<string, string> endpoint in endpoints)
            {
                if (string.Equals(endpoint.Key, endpointId, StringComparison.OrdinalIgnoreCase)) { target = endpoint.Value; break; }
            }
            if (target == null) return -1;
            friendlyName = target;
            string wanted = Normalise(target);
            uint count = waveInGetNumDevs();
            int best = -1;
            int bestScore = -1;
            bool tied = false;
            for (uint i = 0; i < count; i++)
            {
                WAVEINCAPS caps;
                if (waveInGetDevCaps(new UIntPtr(i), out caps, (uint)Marshal.SizeOf(typeof(WAVEINCAPS))) != 0) continue;
                string candidate = Normalise(caps.szPname);
                if (candidate.Length == 0) continue;
                int score = -1;
                if (candidate == wanted) score = 1000;
                else
                {
                    // WinMM truncates names at 31 characters. Accept only a long
                    // truncated prefix (never a short shared prefix such as
                    // "Microphone ("), so a different model is never picked.
                    int shorter = Math.Min(candidate.Length, wanted.Length);
                    if (shorter >= 24 && (wanted.StartsWith(candidate, StringComparison.Ordinal) || candidate.StartsWith(wanted, StringComparison.Ordinal)))
                        score = 500 + shorter;
                }
                if (score > bestScore)
                {
                    bestScore = score;
                    best = (int)i;
                    tied = false;
                }
                else if (score == bestScore && score >= 0)
                {
                    tied = true;
                }
            }
            // Two WinMM inputs with the same name cannot be told apart; treat
            // them as unavailable so callers fall back to the Windows default.
            return tied ? -1 : best;
        }
    }

    // Captures one WinMM input device and exposes 16 kHz mono 16-bit PCM as a
    // Stream for SpeechRecognitionEngine.SetInputToAudioStream. Only used when
    // the user picks a specific microphone; the default mic keeps using
    // System.Speech's own default-device path.
    public class WaveInStream : Stream
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct WAVEFORMATEX
        {
            public ushort wFormatTag;
            public ushort nChannels;
            public uint nSamplesPerSec;
            public uint nAvgBytesPerSec;
            public ushort nBlockAlign;
            public ushort wBitsPerSample;
            public ushort cbSize;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct WAVEHDR
        {
            public IntPtr lpData;
            public uint dwBufferLength;
            public uint dwBytesRecorded;
            public IntPtr dwUser;
            public uint dwFlags;
            public uint dwLoops;
            public IntPtr lpNext;
            public IntPtr dwReserved;
        }

        private delegate void WaveInProc(IntPtr hwi, uint uMsg, IntPtr dwInstance, IntPtr dwParam1, IntPtr dwParam2);

        [DllImport("winmm.dll")]
        private static extern uint waveInOpen(out IntPtr hwi, UIntPtr uDeviceID, ref WAVEFORMATEX format, WaveInProc callback, IntPtr instance, uint flags);
        [DllImport("winmm.dll")]
        private static extern uint waveInPrepareHeader(IntPtr hwi, IntPtr header, uint size);
        [DllImport("winmm.dll")]
        private static extern uint waveInUnprepareHeader(IntPtr hwi, IntPtr header, uint size);
        [DllImport("winmm.dll")]
        private static extern uint waveInAddBuffer(IntPtr hwi, IntPtr header, uint size);
        [DllImport("winmm.dll")]
        private static extern uint waveInStart(IntPtr hwi);
        [DllImport("winmm.dll")]
        private static extern uint waveInStop(IntPtr hwi);
        [DllImport("winmm.dll")]
        private static extern uint waveInReset(IntPtr hwi);
        [DllImport("winmm.dll")]
        private static extern uint waveInClose(IntPtr hwi);

        private const uint CALLBACK_FUNCTION = 0x00030000;
        private const uint WIM_DATA = 0x3C0;
        private const int HEADER_COUNT = 4;
        private static readonly WaveInProc Callback = OnWaveInProc;

        private IntPtr handle = IntPtr.Zero;
        private ushort channels = 1;
        private uint inputRate = 16000;
        private IntPtr[] headers = new IntPtr[HEADER_COUNT];
        private IntPtr[] buffers = new IntPtr[HEADER_COUNT];
        private GCHandle selfHandle;
        private volatile bool closing;
        private int disposed;
        private readonly object sync = new object();
        private readonly Queue<byte[]> ready = new Queue<byte[]>();
        private byte[] current;
        private int currentOffset;
        private bool hasPrev;
        private double prevSample;
        private double frac;
        private int callbackCount;
        private int rearmErrors;

        private WaveInStream() { }

        // One short capture for verification/troubleshooting: reads PCM from
        // the chosen endpoint for the given time, then reports byte count and
        // peak/RMS level. A null result means the endpoint is not mapped.
        public static MicProbeResult Probe(string endpointId, int milliseconds)
        {
            MicProbeResult result = new MicProbeResult();
            string name;
            int index;
            try { index = AudioDevices.ResolveWaveInIndex(endpointId, out name); }
            catch (Exception ex) { result.Error = ex.Message; return result; }
            result.Name = name;
            result.WaveIndex = index;
            if (index < 0) { result.Error = "The selected microphone is not connected."; return result; }
            WaveInStream stream = null;
            try
            {
                stream = Open(index);
                result.Format = stream.inputRate + " Hz / " + stream.channels + " ch";
                int wait = Math.Max(200, Math.Min(5000, milliseconds));
                Thread closer = new Thread(delegate() { Thread.Sleep(wait); try { stream.Dispose(); } catch { } });
                closer.IsBackground = true;
                closer.Start();
                byte[] buffer = new byte[3200];
                int total = 0;
                double peak = 0;
                double sumSq = 0;
                long samples = 0;
                while (true)
                {
                    int got = stream.Read(buffer, 0, buffer.Length);
                    if (got <= 0) break;
                    total += got;
                    for (int i = 0; i + 1 < got; i += 2)
                    {
                        short s = (short)(buffer[i] | (buffer[i + 1] << 8));
                        double v = s / 32768.0;
                        if (Math.Abs(v) > peak) peak = Math.Abs(v);
                        sumSq += v * v;
                        samples++;
                    }
                }
                result.Bytes = total;
                result.Callbacks = stream.callbackCount;
                result.RearmErrors = stream.rearmErrors;
                result.Peak = peak;
                result.Rms = samples > 0 ? Math.Sqrt(sumSq / samples) : 0;
                result.Ok = true;
            }
            catch (Exception ex)
            {
                result.Error = ex.Message;
            }
            finally
            {
                if (stream != null) { try { stream.Dispose(); } catch { } }
            }
            return result;
        }

        public static SpeechAudioFormatInfo SpeechFormat()
        {
            return new SpeechAudioFormatInfo(16000, AudioBitsPerSample.Sixteen, AudioChannel.Mono);
        }

        public static WaveInStream OpenForEndpoint(string endpointId)
        {
            string name;
            int index = AudioDevices.ResolveWaveInIndex(endpointId, out name);
            if (index < 0) return null;
            return Open(index);
        }

        private static WAVEFORMATEX MakeFormat(uint rate, ushort channelCount)
        {
            WAVEFORMATEX f = new WAVEFORMATEX();
            f.wFormatTag = 1;
            f.nChannels = channelCount;
            f.nSamplesPerSec = rate;
            f.wBitsPerSample = 16;
            f.nBlockAlign = (ushort)(channelCount * 2);
            f.nAvgBytesPerSec = rate * f.nBlockAlign;
            f.cbSize = 0;
            return f;
        }

        private static string ErrorText(uint code)
        {
            switch (code)
            {
                case 2: return "The selected microphone is not connected.";
                case 3: return "The selected microphone is disabled in Windows.";
                case 4: return "The selected microphone is busy or in use by another app.";
                case 13: return "Windows denied access to the selected microphone. Check Privacy & security > Microphone.";
                case 32: return "The selected microphone does not support a supported recording format.";
                default: return "The selected microphone could not be opened (waveIn error " + code + ").";
            }
        }

        private static WaveInStream Open(int deviceIndex)
        {
            uint[] rates = new uint[] { 16000, 48000, 44100 };
            ushort[] channelCounts = new ushort[] { 1, 2 };
            uint lastError = 0;
            foreach (ushort ch in channelCounts)
            {
                foreach (uint rate in rates)
                {
                    WAVEFORMATEX fmt = MakeFormat(rate, ch);
                    WaveInStream stream = new WaveInStream();
                    stream.channels = ch;
                    stream.inputRate = rate;
                    stream.selfHandle = GCHandle.Alloc(stream);
                    IntPtr hwi;
                    uint result = waveInOpen(out hwi, new UIntPtr((uint)deviceIndex), ref fmt, Callback, GCHandle.ToIntPtr(stream.selfHandle), CALLBACK_FUNCTION);
                    if (result != 0)
                    {
                        stream.FreeSelfHandle();
                        lastError = result;
                        if (result == 32) continue;
                        throw new InvalidOperationException(ErrorText(result));
                    }
                    stream.handle = hwi;
                    try
                    {
                        stream.StartBuffers(fmt);
                        return stream;
                    }
                    catch
                    {
                        stream.Dispose();
                        throw;
                    }
                }
            }
            throw new InvalidOperationException(ErrorText(lastError == 0 ? 32 : lastError));
        }

        private void FreeSelfHandle()
        {
            if (selfHandle.IsAllocated) selfHandle.Free();
        }

        private void StartBuffers(WAVEFORMATEX fmt)
        {
            uint headerSize = (uint)Marshal.SizeOf(typeof(WAVEHDR));
            int bufferSize = (int)Math.Max(3200, fmt.nAvgBytesPerSec / 10);
            for (int i = 0; i < HEADER_COUNT; i++)
            {
                buffers[i] = Marshal.AllocHGlobal(bufferSize);
                headers[i] = Marshal.AllocHGlobal((int)headerSize);
                WAVEHDR hdr = new WAVEHDR();
                hdr.lpData = buffers[i];
                hdr.dwBufferLength = (uint)bufferSize;
                Marshal.StructureToPtr(hdr, headers[i], false);
                uint result = waveInPrepareHeader(handle, headers[i], headerSize);
                if (result != 0) throw new InvalidOperationException(ErrorText(result));
                result = waveInAddBuffer(handle, headers[i], headerSize);
                if (result != 0) throw new InvalidOperationException(ErrorText(result));
            }
            uint started = waveInStart(handle);
            if (started != 0) throw new InvalidOperationException(ErrorText(started));
        }

        private static void OnWaveInProc(IntPtr hwi, uint uMsg, IntPtr dwInstance, IntPtr dwParam1, IntPtr dwParam2)
        {
            if (uMsg != WIM_DATA || dwInstance == IntPtr.Zero) return;
            try
            {
                GCHandle gch = GCHandle.FromIntPtr(dwInstance);
                WaveInStream stream = gch.Target as WaveInStream;
                if (stream != null) stream.OnBuffer(dwParam1);
            }
            catch { }
        }

        private void OnBuffer(IntPtr headerPtr)
        {
            if (headerPtr == IntPtr.Zero || closing) return;
            callbackCount++;
            WAVEHDR hdr = (WAVEHDR)Marshal.PtrToStructure(headerPtr, typeof(WAVEHDR));
            int recorded = (int)hdr.dwBytesRecorded;
            if (recorded > 0)
            {
                byte[] raw = new byte[recorded];
                Marshal.Copy(hdr.lpData, raw, 0, recorded);
                byte[] converted = ConvertRaw(raw);
                if (converted.Length > 0)
                {
                    lock (sync)
                    {
                        ready.Enqueue(converted);
                        Monitor.PulseAll(sync);
                    }
                }
            }
            if (!closing)
            {
                if (!Rearm(headerPtr, hdr)) rearmErrors++;
            }
        }

        // A completed buffer must be unprepared and prepared again before it
        // can be queued for more capture; re-adding it directly stops callbacks
        // after the first HEADER_COUNT buffers.
        private bool Rearm(IntPtr headerPtr, WAVEHDR hdr)
        {
            uint headerSize = (uint)Marshal.SizeOf(typeof(WAVEHDR));
            uint result = waveInUnprepareHeader(handle, headerPtr, headerSize);
            if (result != 0 && result != 10) return false;
            hdr.dwBytesRecorded = 0;
            hdr.dwFlags = 0;
            hdr.dwLoops = 0;
            Marshal.StructureToPtr(hdr, headerPtr, false);
            result = waveInPrepareHeader(handle, headerPtr, headerSize);
            if (result != 0) return false;
            result = waveInAddBuffer(handle, headerPtr, headerSize);
            return result == 0;
        }

        private static short ToPcm16(double sample)
        {
            double clamped = Math.Max(-1.0, Math.Min(1.0, sample));
            if (clamped < 0) return (short)Math.Round(clamped * 32768.0);
            return (short)Math.Round(clamped * 32767.0);
        }

        private byte[] ConvertRaw(byte[] raw)
        {
            int frameBytes = channels * 2;
            int frames = raw.Length / frameBytes;
            if (frames <= 0) return new byte[0];
            if (channels == 1 && inputRate == 16000)
            {
                byte[] direct = new byte[frames * 2];
                Buffer.BlockCopy(raw, 0, direct, 0, direct.Length);
                return direct;
            }
            List<short> output = new List<short>(frames * 2);
            double step = (double)inputRate / 16000.0;
            for (int f = 0; f < frames; f++)
            {
                int off = f * frameBytes;
                double sample;
                if (channels == 1)
                {
                    sample = (short)(raw[off] | (raw[off + 1] << 8)) / 32768.0;
                }
                else
                {
                    double left = (short)(raw[off] | (raw[off + 1] << 8));
                    double right = (short)(raw[off + 2] | (raw[off + 3] << 8));
                    sample = ((left + right) / 2.0) / 32768.0;
                }
                if (inputRate == 16000)
                {
                    output.Add(ToPcm16(sample));
                    continue;
                }
                if (!hasPrev)
                {
                    prevSample = sample;
                    hasPrev = true;
                    frac = 0;
                    continue;
                }
                while (frac < 1.0)
                {
                    output.Add(ToPcm16(prevSample + (sample - prevSample) * frac));
                    frac += step;
                }
                frac -= 1.0;
                prevSample = sample;
            }
            byte[] bytes = new byte[output.Count * 2];
            for (int i = 0; i < output.Count; i++)
            {
                short s = output[i];
                bytes[i * 2] = (byte)(s & 0xFF);
                bytes[i * 2 + 1] = (byte)((s >> 8) & 0xFF);
            }
            return bytes;
        }

        public override bool CanRead { get { return true; } }
        public override bool CanSeek { get { return false; } }
        public override bool CanWrite { get { return true; } }
        // System.Speech calls Length/Position/Seek while setting up audio input,
        // and treats a short Read as end-of-file. Keep live capture infinite by
        // returning benign seek values and filling every Read request.
        public override long Length { get { return -1L; } }
        public override long Position { get { return 0L; } set { } }
        public override void Flush() { }
        public override long Seek(long offset, SeekOrigin origin) { return 0L; }
        public override void SetLength(long value) { }
        public override void Write(byte[] buffer, int offset, int count) { }

        public override int Read(byte[] buffer, int offset, int count)
        {
            if (count <= 0) return 0;
            int filled = 0;
            lock (sync)
            {
                while (filled < count)
                {
                    while ((current == null || currentOffset >= current.Length) && ready.Count > 0)
                    {
                        current = ready.Dequeue();
                        currentOffset = 0;
                    }
                    if (current != null && currentOffset < current.Length)
                    {
                        int available = current.Length - currentOffset;
                        int take = Math.Min(available, count - filled);
                        Buffer.BlockCopy(current, currentOffset, buffer, offset + filled, take);
                        currentOffset += take;
                        filled += take;
                        if (currentOffset >= current.Length)
                        {
                            current = null;
                            currentOffset = 0;
                        }
                        continue;
                    }
                    if (closing) return 0;
                    Monitor.Wait(sync, 100);
                    if (closing && ready.Count == 0 && (current == null || currentOffset >= current.Length)) return 0;
                }
            }
            return filled;
        }

        protected override void Dispose(bool disposing)
        {
            if (Interlocked.Exchange(ref disposed, 1) != 0) return;
            closing = true;
            lock (sync) { Monitor.PulseAll(sync); }
            try { if (handle != IntPtr.Zero) { waveInStop(handle); waveInReset(handle); } } catch { }
            uint headerSize = (uint)Marshal.SizeOf(typeof(WAVEHDR));
            for (int i = 0; i < HEADER_COUNT; i++)
            {
                if (headers[i] != IntPtr.Zero)
                {
                    try { if (handle != IntPtr.Zero) waveInUnprepareHeader(handle, headers[i], headerSize); } catch { }
                    Marshal.FreeHGlobal(headers[i]);
                    headers[i] = IntPtr.Zero;
                }
                if (buffers[i] != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(buffers[i]);
                    buffers[i] = IntPtr.Zero;
                }
            }
            try { if (handle != IntPtr.Zero) waveInClose(handle); } catch { }
            handle = IntPtr.Zero;
            if (selfHandle.IsAllocated) selfHandle.Free();
            base.Dispose(disposing);
        }
    }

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
        static WaveInStream activeStream;
        static TextWriter output;

        static void CloseActiveStream()
        {
            WaveInStream stream = null;
            lock (gate)
            {
                stream = activeStream;
                activeStream = null;
            }
            if (stream != null)
            {
                try { stream.Dispose(); } catch { }
            }
        }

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
            CloseActiveStream();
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

        static bool Start(bool fromWav, string wavPath, float maxSec, int silence, float confidence, string deviceId)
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
                CloseActiveStream();
                if (fromWav)
                {
                    engine.SetInputToWaveFile(wavPath);
                }
                else
                {
                    bool selected = false;
                    if (!string.IsNullOrEmpty(deviceId))
                    {
                        WaveInStream mic = null;
                        try
                        {
                            mic = WaveInStream.OpenForEndpoint(deviceId);
                            if (mic != null)
                            {
                                engine.SetInputToAudioStream(mic, WaveInStream.SpeechFormat());
                                lock (gate) { activeStream = mic; }
                                selected = true;
                            }
                        }
                        catch
                        {
                            if (mic != null) { try { mic.Dispose(); } catch { } }
                        }
                    }
                    // Missing, unplugged or unopenable chosen mic: follow the Windows default.
                    if (!selected) engine.SetInputToDefaultAudioDevice();
                }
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
                CloseActiveStream();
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
            CloseActiveStream();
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
                        string chosen = parts.Length >= 5 ? string.Join(" ", parts, 4, parts.Length - 4) : "";
                        Start(false, "", maxSec, silence, conf, chosen);
                    }
                    else if (parts[0] == "WAV" && parts.Length >= 5)
                    {
                        // Test hook: recognise a WAV file instead of the microphone.
                        float maxSec = float.Parse(parts[2], CultureInfo.InvariantCulture);
                        int silence = int.Parse(parts[3], CultureInfo.InvariantCulture);
                        float conf = float.Parse(parts[4], CultureInfo.InvariantCulture);
                        Start(true, parts[1], maxSec, silence, conf, "");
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
            CloseActiveStream();
            try { if (engine != null) { engine.Dispose(); engine = null; } } catch { }
        }
    }
}
'@
  Add-Type -TypeDefinition $source -ReferencedAssemblies "System.Speech"
  if ($Mode -eq "stream") {
    [SollsticeAudio.StreamRecognizer]::Run()
    exit 0
  }
}

if ($Mode -eq "miccheck") {
  try {
    $r = [SollsticeAudio.WaveInStream]::Probe($DeviceId, $Seconds * 1000)
    Write-Json @{ ok = [bool]$r.Ok; error = $r.Error; name = $r.Name; wave_index = $r.WaveIndex; bytes = $r.Bytes; callbacks = $r.Callbacks; rearm_errors = $r.RearmErrors; peak = [Math]::Round($r.Peak, 4); rms = [Math]::Round($r.Rms, 4); format = $r.Format }
  } catch {
    Write-Json @{ ok = $false; error = $_.Exception.Message }
  }
  exit 0
}

if ($Mode -eq "mics") {
  try {
    $list = @()
    foreach ($d in [SollsticeAudio.AudioDevices]::List()) {
      $list += @{ id = $d.Id; name = $d.Name; is_default = [bool]$d.IsDefault }
    }
    Write-Json @{ ok = $true; devices = @($list); default_id = [SollsticeAudio.AudioDevices]::DefaultId }
  } catch {
    Write-Json @{ ok = $false; devices = @(); default_id = $null; error = $_.Exception.Message }
  }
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
    $stream = $null
    if ($DeviceId -ne "") {
      try {
        $stream = [SollsticeAudio.WaveInStream]::OpenForEndpoint($DeviceId)
      } catch {
        $stream = $null
      }
    }
    if ($stream) {
      try {
        $engine.SetInputToAudioStream([System.IO.Stream]$stream, [SollsticeAudio.WaveInStream]::SpeechFormat())
      } catch {
        try { $stream.Dispose() } catch { }
        $stream = $null
        $engine.SetInputToDefaultAudioDevice()
      }
    } else {
      $engine.SetInputToDefaultAudioDevice()
    }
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
    $detail = $_.Exception.Message
    if ($detail -match 'audio|microphone|0x80045509|access is denied|not found|not present|no sound') {
      $detail = "The microphone is not available. Check that a microphone is connected and that Sollstice is allowed to use it in Windows Settings > Privacy & security > Microphone. ($detail)"
    }
    Write-Json @{ ok = $false; text = ""; error = $detail }
  } finally {
    if ($stream) { try { $stream.Dispose() } catch { } }
    if ($engine) { try { $engine.Dispose() } catch { } }
  }
  exit 0
}

Write-Json @{ ok = $false; error = "Unknown voice mode." }
exit 0
