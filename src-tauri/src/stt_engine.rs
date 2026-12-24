//! Local Whisper speech-to-text engine (whisper.cpp).
//!
//! Sollstice runs the official whisper.cpp `whisper-server` as one warm child
//! process on `127.0.0.1`, so the model stays loaded between utterances and a
//! short sentence is transcribed in well under a second on a CUDA GPU (a few
//! seconds on CPU). Nothing leaves this PC.
//!
//! Install layout under `<app data>/stt/`:
//!   `bin-cpu/`  official Windows CPU build (always installed)
//!   `bin-cuda/` official Windows CUDA 12 build (installed when an NVIDIA
//!               driver is present; the CPU build is the automatic fallback)
//!   `models/`   ggml Whisper model + Silero VAD helper
//!
//! Downloads are verified against their exact expected byte size before they
//! are used. Both archives and models are fetched only when the user presses
//! Install in Voice settings (or picks a model that is not downloaded yet).

use crate::logging;
use crate::models::{SttEngineStatus, SttModelInfo};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex as AsyncMutex;

/// whisper.cpp release used by Sollstice (nightly b5907 = v1.9.6, November 2026).
pub const ENGINE_VERSION: &str = "whisper.cpp v1.9.6 (b5907)";
pub const ENGINE_CPU_URL: &str =
    "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip";
pub const ENGINE_CPU_BYTES: u64 = 9_168_428;
pub const ENGINE_CUDA_URL: &str =
    "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-win-cuda-12.4.0-x64.zip";
pub const ENGINE_CUDA_BYTES: u64 = 735_571_214;
pub const VAD_URL: &str =
    "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v6.2.0.bin";
pub const VAD_FILE: &str = "ggml-silero-v6.2.0.bin";
pub const VAD_BYTES: u64 = 885_098;
/// Phrase hint sent to the OpenAI-compatible speech provider, which accepts a
/// `prompt` field for vocabulary hints. The local whisper.cpp engine sends no
/// prompt: an evaluation showed that a prompt with the product name made the
/// model mishear words and drop punctuation (see docs/RESEARCH.md). For every
/// provider `correct_brand_words` guarantees the spelling in the transcript.
pub const SPEECH_VOCAB_HINT: &str = "Sollstice";

pub struct ModelSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub description: &'static str,
}

/// Local Whisper models Sollstice can install. Large v3 Turbo is the default:
/// strong on British and other accents, punctuation and noisy rooms.
pub const MODELS: [ModelSpec; 2] = [
    ModelSpec {
        id: "large-v3-turbo",
        label: "Whisper Large v3 Turbo",
        file: "ggml-large-v3-turbo-q5_0.bin",
        url:
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
        bytes: 574_041_195,
        description:
            "Best accuracy for accents, noise, punctuation and full sentences. About 547 MB.",
    },
    ModelSpec {
        id: "small",
        label: "Whisper Small",
        file: "ggml-small-q5_1.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
        bytes: 190_085_487,
        description: "Lighter and faster on older PCs without a GPU. About 181 MB.",
    },
];

pub fn model_spec(id: &str) -> Option<&'static ModelSpec> {
    MODELS.iter().find(|m| m.id == id)
}

fn stt_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("stt")
}

fn bin_dir(data_dir: &Path, cuda: bool) -> PathBuf {
    stt_dir(data_dir).join(if cuda { "bin-cuda" } else { "bin-cpu" })
}

fn models_dir(data_dir: &Path) -> PathBuf {
    stt_dir(data_dir).join("models")
}

fn downloads_dir(data_dir: &Path) -> PathBuf {
    stt_dir(data_dir).join("downloads")
}

fn engine_bin(data_dir: &Path, cuda: bool) -> PathBuf {
    bin_dir(data_dir, cuda).join("whisper-server.exe")
}

fn model_path(data_dir: &Path, spec: &ModelSpec) -> PathBuf {
    models_dir(data_dir).join(spec.file)
}

fn vad_path(data_dir: &Path) -> PathBuf {
    models_dir(data_dir).join(VAD_FILE)
}

fn file_size(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| m.len())
}

fn file_matches(path: &Path, expected: u64) -> bool {
    file_size(path) == Some(expected)
}

/// True when this PC has an NVIDIA driver (so the CUDA build can be used).
fn nvidia_driver_present() -> bool {
    #[cfg(windows)]
    {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        Path::new(&root)
            .join("System32")
            .join("nvcuda.dll")
            .is_file()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn engine_installed_in(data_dir: &Path, cuda: bool) -> bool {
    let exe = engine_bin(data_dir, cuda);
    let dll = bin_dir(data_dir, cuda).join("whisper.dll");
    exe.is_file() && dll.is_file()
}

/// Synchronous readiness check (no server started): the Whisper engine, the
/// voice activity helper and the selected model are installed and complete.
/// Returns a short explanation when something still needs to be downloaded.
pub fn local_readiness(data_dir: &Path, selected_model: &str) -> (bool, Option<String>) {
    let engine = engine_installed_in(data_dir, false) || engine_installed_in(data_dir, true);
    let vad = file_matches(&vad_path(data_dir), VAD_BYTES);
    let spec = model_spec(selected_model);
    let model_ready = spec
        .map(|s| file_matches(&model_path(data_dir, s), s.bytes))
        .unwrap_or(false);
    if !spec.is_some() {
        return (
            false,
            Some("Choose a supported local Whisper model in Voice settings.".into()),
        );
    }
    if !engine {
        return (
            false,
            Some("The Local Whisper engine is not installed yet. Download it in Voice settings or choose an OpenAI-compatible speech endpoint.".into()),
        );
    }
    if !vad {
        return (
            false,
            Some("The Local Whisper voice activity helper is not installed yet. Finish the engine download in Voice settings.".into()),
        );
    }
    if !model_ready {
        return (
            false,
            Some("The selected Local Whisper model is not downloaded yet. Download it in Voice settings or choose an OpenAI-compatible speech endpoint.".into()),
        );
    }
    (true, None)
}

fn emit_progress(
    app: Option<&AppHandle>,
    model: &str,
    stage: &str,
    label: &str,
    downloaded: u64,
    total: u64,
) {
    if let Some(app) = app {
        let percent = if total > 0 {
            ((downloaded.min(total) as f64 / total as f64) * 100.0).round() as u32
        } else {
            0
        };
        let _ = app.emit(
            "stt:install_progress",
            json!({
                "model": model,
                "stage": stage,
                "label": label,
                "downloaded": downloaded,
                "total": total,
                "percent": percent,
            }),
        );
    }
}

/// Keeps the speech server inside a Windows Job Object with
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. The OS then stops whisper-server even
/// when Sollstice is killed abruptly (Task Manager, a crash, a build tool), so an
/// orphaned model can never stay in GPU memory or hold the model file open.
/// The handle closes in `Drop`, which also kills the child.
#[cfg(windows)]
struct JobGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

// The handle is owned only by this guard and closed once in `Drop`.
#[cfg(windows)]
unsafe impl Send for JobGuard {}
#[cfg(windows)]
unsafe impl Sync for JobGuard {}

#[cfg(windows)]
impl Drop for JobGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(windows)]
fn kill_on_close_job(child: &Child) -> Option<JobGuard> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let configured = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) != 0;
        let raw = child.raw_handle().unwrap_or(std::ptr::null_mut());
        let assigned = configured && !raw.is_null() && AssignProcessToJobObject(job, raw) != 0;
        if !assigned {
            CloseHandle(job);
            return None;
        }
        Some(JobGuard { handle: job })
    }
}

#[cfg(not(windows))]
struct JobGuard;

#[cfg(not(windows))]
fn kill_on_close_job(_child: &Child) -> Option<JobGuard> {
    None
}

struct Server {
    child: Child,
    port: u16,
    model: String,
    cuda: bool,
    stderr_tail: Arc<Mutex<String>>,
    /// Must outlive the child: dropping it kills the process (see `JobGuard`).
    _job: Option<JobGuard>,
}

/// Warm whisper.cpp server plus the installer for its binary and models.
pub struct SttEngine {
    /// Serialises transcriptions (one request at a time keeps latency stable).
    work: AsyncMutex<()>,
    /// Serialises installs.
    install: AsyncMutex<()>,
    server: AsyncMutex<Option<Server>>,
    http: reqwest::Client,
    download_http: reqwest::Client,
}

impl Default for SttEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SttEngine {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let download_http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .user_agent(format!("Sollstice/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            work: AsyncMutex::new(()),
            install: AsyncMutex::new(()),
            server: AsyncMutex::new(None),
            http,
            download_http,
        }
    }

    /// Stop the warm server without waiting (used when the app quits).
    pub fn kill_now(&self) {
        if let Ok(mut guard) = self.server.try_lock() {
            if let Some(mut srv) = guard.take() {
                let _ = srv.child.start_kill();
            }
        }
    }

    async fn stop_server(&self) {
        let mut guard = self.server.lock().await;
        if let Some(mut srv) = guard.take() {
            let _ = srv.child.kill().await;
            let _ = srv.child.wait().await;
        }
    }

    /// Current state for the Voice settings screen.
    pub async fn status(&self, data_dir: &Path, selected_model: &str) -> SttEngineStatus {
        let cpu = engine_installed_in(data_dir, false);
        let cuda = engine_installed_in(data_dir, true);
        let vad = file_matches(&vad_path(data_dir), VAD_BYTES);
        let models = MODELS
            .iter()
            .map(|spec| SttModelInfo {
                id: spec.id.to_string(),
                label: spec.label.to_string(),
                description: spec.description.to_string(),
                size_bytes: spec.bytes,
                installed: file_matches(&model_path(data_dir, spec), spec.bytes),
                selected: spec.id == selected_model,
            })
            .collect::<Vec<_>>();
        let selected_spec = model_spec(selected_model);
        let selected_installed = selected_spec
            .map(|s| file_matches(&model_path(data_dir, s), s.bytes))
            .unwrap_or(false);

        let mut guard = self.server.lock().await;
        let (server_running, gpu_accelerated) = match guard.as_mut() {
            Some(srv) => {
                let alive = matches!(srv.child.try_wait(), Ok(None));
                (alive, alive && srv.cuda)
            }
            None => (false, false),
        };
        drop(guard);

        let detail = if !cpu && !cuda {
            Some("The local speech engine is not installed yet. Install it to use accurate offline transcription.".into())
        } else if !selected_installed {
            Some(format!(
                "{} is not downloaded yet.",
                selected_spec
                    .map(|s| s.label)
                    .unwrap_or("The selected model")
            ))
        } else if cuda && !server_running {
            Some("Installed and ready. The NVIDIA GPU build starts with the first capture.".into())
        } else if !cuda && server_running {
            Some("Running on the CPU build. Install the NVIDIA build if a CUDA GPU driver becomes available.".into())
        } else {
            None
        };

        SttEngineStatus {
            engine_installed: cpu || cuda,
            cuda_installed: cuda,
            engine_version: ENGINE_VERSION.to_string(),
            server_running,
            gpu_accelerated,
            selected_model: selected_model.to_string(),
            vad_installed: vad,
            models,
            detail,
        }
    }

    // -----------------------------------------------------------------------
    // Installer
    // -----------------------------------------------------------------------

    /// Download and verify the engine binaries, VAD helper and one model.
    /// A CUDA download/extract failure never fails the install: the CPU build
    /// is kept and the problem is logged and reported in `detail`.
    pub async fn install(
        &self,
        app: Option<AppHandle>,
        data_dir: &Path,
        model_id: &str,
    ) -> Result<SttEngineStatus, String> {
        let spec = model_spec(model_id)
            .ok_or_else(|| format!("Unknown local speech model `{model_id}`."))?;
        let _install_guard = self.install.lock().await;
        let downloads = downloads_dir(data_dir);
        std::fs::create_dir_all(&downloads)
            .map_err(|e| format!("Could not create the speech engine folder: {e}"))?;
        std::fs::create_dir_all(models_dir(data_dir))
            .map_err(|e| format!("Could not create the speech model folder: {e}"))?;

        // Installing replaces files the running server holds open.
        self.stop_server().await;

        let mut notes: Vec<String> = Vec::new();

        // 1. CPU engine (small, always works).
        if !engine_installed_in(data_dir, false) {
            logging::info("stt", "Installing the local speech engine (CPU build)");
            let zip = downloads.join("whisper-cpu.zip");
            let result = async {
                self.download_file(
                    app.as_ref(),
                    model_id,
                    "engine-cpu",
                    "Downloading the speech engine",
                    ENGINE_CPU_URL,
                    &zip,
                    Some(ENGINE_CPU_BYTES),
                )
                .await?;
                expand_and_install_binaries(&zip, data_dir, false).await
            }
            .await;
            let _ = std::fs::remove_file(&zip);
            if let Err(e) = result {
                logging::error("stt", format!("CPU speech engine install failed: {e}"));
                emit_progress(app.as_ref(), model_id, "error", &e, 0, 0);
                return Err(e);
            }
        }

        // 2. Optional NVIDIA CUDA engine.
        if nvidia_driver_present() && !engine_installed_in(data_dir, true) {
            logging::info("stt", "Installing the NVIDIA (CUDA) speech engine build");
            let zip = downloads.join("whisper-cuda.zip");
            let result = async {
                self.download_file(
                    app.as_ref(),
                    model_id,
                    "engine-cuda",
                    "Downloading the NVIDIA speech engine (about 700 MB)",
                    ENGINE_CUDA_URL,
                    &zip,
                    Some(ENGINE_CUDA_BYTES),
                )
                .await?;
                expand_and_install_binaries(&zip, data_dir, true).await
            }
            .await;
            let _ = std::fs::remove_file(&zip);
            if let Err(e) = result {
                let note = format!(
                    "The NVIDIA speech engine could not be installed ({e}). Sollstice will use the CPU engine instead."
                );
                logging::warn("stt", &note);
                notes.push(note);
            }
        }

        // 3. Silero VAD helper (small; filters silence and noise before decoding).
        if !file_matches(&vad_path(data_dir), VAD_BYTES) {
            self.download_file(
                app.as_ref(),
                model_id,
                "vad",
                "Downloading the voice activity helper",
                VAD_URL,
                &vad_path(data_dir),
                Some(VAD_BYTES),
            )
            .await
            .map_err(|e| {
                logging::error("stt", format!("Voice activity model download failed: {e}"));
                e
            })?;
        }

        // 4. The speech model itself.
        let model = model_path(data_dir, spec);
        if !file_matches(&model, spec.bytes) {
            let label = format!(
                "Downloading {} (about {} MB)",
                spec.label,
                spec.bytes / 1_000_000
            );
            logging::info("stt", format!("Downloading local speech model {}", spec.id));
            self.download_file(
                app.as_ref(),
                model_id,
                "model",
                &label,
                spec.url,
                &model,
                Some(spec.bytes),
            )
            .await
            .map_err(|e| {
                logging::error("stt", format!("Speech model download failed: {e}"));
                emit_progress(app.as_ref(), model_id, "error", &e, 0, 0);
                e
            })?;
        }

        emit_progress(
            app.as_ref(),
            model_id,
            "done",
            &format!("{} is ready", spec.label),
            spec.bytes,
            spec.bytes,
        );
        logging::info(
            "stt",
            format!(
                "Speech engine ready: {} ({}), CUDA build {}",
                spec.label,
                spec.id,
                if engine_installed_in(data_dir, true) {
                    "installed"
                } else {
                    "not installed"
                }
            ),
        );
        let mut status = self.status(data_dir, model_id).await;
        if !notes.is_empty() {
            status.detail = Some(notes.join(" "));
        }
        Ok(status)
    }

    #[allow(clippy::too_many_arguments)]
    async fn download_file(
        &self,
        app: Option<&AppHandle>,
        model_id: &str,
        stage: &str,
        label: &str,
        url: &str,
        dest: &Path,
        expected: Option<u64>,
    ) -> Result<u64, String> {
        if let Some(size) = expected {
            if file_matches(dest, size) {
                return Ok(size);
            }
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create the download folder: {e}"))?;
        }
        let name = dest
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download.bin");
        let part = dest.with_file_name(format!("{name}.part"));
        let _ = std::fs::remove_file(&part);
        let result = self
            .download_inner(app, model_id, stage, label, url, dest, &part, expected)
            .await;
        if result.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn download_inner(
        &self,
        app: Option<&AppHandle>,
        model_id: &str,
        stage: &str,
        label: &str,
        url: &str,
        dest: &Path,
        part: &Path,
        expected: Option<u64>,
    ) -> Result<u64, String> {
        let request = self.download_http.get(url).send();
        let resp = match tokio::time::timeout(Duration::from_secs(60), request).await {
            Ok(Ok(resp)) => resp,
            Ok(Err(e)) => {
                return Err(format!(
                    "Could not reach the download server. Check your internet connection and try again. ({e})"
                ))
            }
            Err(_) => {
                return Err(
                    "The download server took too long to answer. Check your internet connection and try again."
                        .into(),
                )
            }
        };
        if !resp.status().is_success() {
            return Err(format!(
                "The download server refused the request (HTTP {}). Try again later.",
                resp.status().as_u16()
            ));
        }
        let total = resp.content_length().or(expected).unwrap_or(0);
        let mut file = tokio::fs::File::create(part)
            .await
            .map_err(|e| format!("Could not save the download: {e}"))?;
        let mut stream = resp.bytes_stream();
        let mut downloaded = 0u64;
        let mut last_emit = Instant::now() - Duration::from_secs(1);
        loop {
            let next = match tokio::time::timeout(Duration::from_secs(90), stream.next()).await {
                Ok(next) => next,
                Err(_) => {
                    return Err(
                        "The download stalled. Check your internet connection and try again."
                            .into(),
                    )
                }
            };
            let Some(item) = next else { break };
            let bytes = item.map_err(|e| format!("The download was interrupted: {e}"))?;
            file.write_all(&bytes)
                .await
                .map_err(|e| format!("Could not write the download to disk: {e}"))?;
            downloaded += bytes.len() as u64;
            if last_emit.elapsed() >= Duration::from_millis(250) {
                emit_progress(app, model_id, stage, label, downloaded, total);
                last_emit = Instant::now();
            }
        }
        file.flush()
            .await
            .map_err(|e| format!("Could not finish writing the download: {e}"))?;
        drop(file);
        if downloaded == 0 {
            return Err("The download was empty. Try again later.".into());
        }
        if let Some(size) = expected {
            if downloaded != size {
                return Err(format!(
                    "The download was incomplete ({} of {} bytes). Check your internet connection and try again.",
                    downloaded, size
                ));
            }
        }
        if dest.exists() {
            let _ = std::fs::remove_file(dest);
        }
        std::fs::rename(part, dest).map_err(|e| format!("Could not finish the download: {e}"))?;
        emit_progress(
            app,
            model_id,
            stage,
            label,
            downloaded,
            total.max(downloaded),
        );
        Ok(downloaded)
    }

    // -----------------------------------------------------------------------
    // Warm server and transcription
    // -----------------------------------------------------------------------

    async fn ensure_server(
        &self,
        data_dir: &Path,
        model_id: &str,
    ) -> Result<(u16, bool, Arc<Mutex<String>>), String> {
        let spec = model_spec(model_id)
            .ok_or_else(|| format!("Unknown local speech model `{model_id}`."))?;
        {
            let mut guard = self.server.lock().await;
            if let Some(srv) = guard.as_mut() {
                if srv.model == model_id && matches!(srv.child.try_wait(), Ok(None)) {
                    return Ok((srv.port, srv.cuda, srv.stderr_tail.clone()));
                }
            }
            if let Some(mut old) = guard.take() {
                let _ = old.child.kill().await;
                let _ = old.child.wait().await;
            }
        }

        let cpu = engine_installed_in(data_dir, false);
        let cuda = engine_installed_in(data_dir, true);
        if !cpu && !cuda {
            return Err(
                "The local speech engine is not installed yet. Open Voice settings and press Install speech engine."
                    .into(),
            );
        }
        let model = model_path(data_dir, spec);
        if !file_matches(&model, spec.bytes) {
            return Err(format!(
                "The {} model is not downloaded yet. Open Voice settings and press Install / Download.",
                spec.label
            ));
        }
        let mut candidates: Vec<bool> = Vec::new();
        if cuda {
            candidates.push(true);
        }
        if cpu {
            candidates.push(false);
        }
        let mut errors: Vec<String> = Vec::new();
        for use_cuda in candidates {
            match self.spawn_server(data_dir, model_id, use_cuda).await {
                Ok(srv) => {
                    let out = (srv.port, srv.cuda, srv.stderr_tail.clone());
                    *self.server.lock().await = Some(srv);
                    return Ok(out);
                }
                Err(e) => {
                    logging::warn(
                        "stt",
                        format!(
                            "Speech engine start failed ({}): {e}",
                            if use_cuda { "CUDA" } else { "CPU" }
                        ),
                    );
                    errors.push(e);
                }
            }
        }
        Err(errors
            .pop()
            .unwrap_or_else(|| "The local speech engine could not start.".into()))
    }

    async fn spawn_server(
        &self,
        data_dir: &Path,
        model_id: &str,
        use_cuda: bool,
    ) -> Result<Server, String> {
        let spec = model_spec(model_id).ok_or_else(|| "Unknown local speech model.".to_string())?;
        let dir = bin_dir(data_dir, use_cuda);
        let exe = dir.join("whisper-server.exe");
        if !exe.is_file() {
            return Err("The speech engine build is not installed.".into());
        }
        let model = model_path(data_dir, spec);
        let port = free_port()?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(4, 12))
            .unwrap_or(6);
        let mut cmd = Command::new(&exe);
        cmd.current_dir(&dir)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("-m")
            .arg(&model)
            .arg("-l")
            .arg("en")
            .arg("-t")
            .arg(threads.to_string())
            .arg("-sns");
        // Silero VAD trims silence and noise and pads speech by 150 ms so
        // quiet first and last syllables are not clipped.
        let vad = vad_path(data_dir);
        if file_matches(&vad, VAD_BYTES) {
            cmd.arg("--vad").arg("-vm").arg(&vad).arg("-vp").arg("150");
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start whisper-server.exe: {e}"))?;
        // Tie the server's lifetime to this process straight after spawning, so
        // even a hard kill during startup cannot leave an orphan behind.
        let job = kill_on_close_job(&child);

        let stderr_tail = Arc::new(Mutex::new(String::new()));
        if let Some(stderr) = child.stderr.take() {
            let tail = stderr_tail.clone();
            let label = format!("{} ({})", spec.label, if use_cuda { "CUDA" } else { "CPU" });
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    {
                        let mut guard = tail.lock().unwrap_or_else(|p| p.into_inner());
                        if guard.len() > 6000 {
                            // Cut at a character boundary: model paths can contain
                            // non-ASCII user names, and draining mid-character panics.
                            let mut cut = guard.len() - 3000;
                            while !guard.is_char_boundary(cut) {
                                cut += 1;
                            }
                            guard.drain(..cut);
                        }
                        guard.push_str(&line);
                        guard.push('\n');
                    }
                    let lower = line.to_ascii_lowercase();
                    if lower.contains("error") || lower.contains("failed to") {
                        logging::warn(
                            "stt",
                            format!(
                                "whisper server {label}: {}",
                                line.chars().take(200).collect::<String>()
                            ),
                        );
                    }
                }
            });
        }

        let started = Instant::now();
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                let tail = stderr_tail
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone();
                let hint = tail
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("")
                    .chars()
                    .take(180)
                    .collect::<String>();
                return Err(format!(
                    "The speech engine stopped while starting ({status}). {hint}"
                ));
            }
            if tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .is_ok()
            {
                break;
            }
            if started.elapsed() > Duration::from_secs(60) {
                let _ = child.kill().await;
                return Err(
                    "The speech engine did not start in time. Try again, or choose the lighter Whisper Small model in Voice settings."
                        .into(),
                );
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        logging::info(
            "stt",
            format!(
                "Local speech server ready: {} on {} in {} ms",
                spec.label,
                if use_cuda { "CUDA (NVIDIA GPU)" } else { "CPU" },
                started.elapsed().as_millis()
            ),
        );
        Ok(Server {
            child,
            port,
            model: model_id.to_string(),
            cuda: use_cuda,
            stderr_tail,
            _job: job,
        })
    }

    /// Transcribe one complete 16 kHz mono 16-bit WAV utterance.
    pub async fn transcribe(
        &self,
        data_dir: &Path,
        model_id: &str,
        wav: Vec<u8>,
        partial: bool,
    ) -> Result<String, String> {
        let _work = self.work.lock().await;
        let (port, cuda, stderr_tail) = self.ensure_server(data_dir, model_id).await?;
        let started = Instant::now();
        let part = reqwest::multipart::Part::bytes(wav)
            .file_name("audio.wav")
            .mime_str("audio/wav")
            .map_err(|e| format!("Could not prepare the audio: {e}"))?;
        let form = reqwest::multipart::Form::new()
            .text("response_format", "json")
            .text("language", "en")
            .text("temperature", "0.0")
            .part("file", part);
        let response = self
            .http
            .post(format!("http://127.0.0.1:{port}/inference"))
            .timeout(Duration::from_secs(120))
            .multipart(form)
            .send()
            .await;
        let resp = match response {
            Ok(resp) => resp,
            Err(e) => {
                // The server may have crashed (GPU driver reset, model removed).
                // Drop it so the next call starts a fresh one.
                self.stop_server().await;
                let tail = stderr_tail
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone();
                let hint = tail
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("")
                    .chars()
                    .take(180)
                    .collect::<String>();
                logging::error(
                    "stt",
                    format!("Local speech server request failed: {e} {hint}"),
                );
                return Err(format!(
                    "The local speech engine did not answer. It will restart on the next try. {hint}"
                ));
            }
        };
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!(
                "The local speech engine refused the audio (HTTP {}): {}",
                status.as_u16(),
                body.chars().take(200).collect::<String>()
            ));
        }
        let value: Value = serde_json::from_str(&body)
            .map_err(|_| "The local speech engine returned an unreadable response.".to_string())?;
        let raw = value.get("text").and_then(|t| t.as_str()).unwrap_or("");
        let text = clean_transcript(raw);
        logging::debug(
            "stt",
            format!(
                "Whisper ({}) {} transcription: {} chars in {} ms",
                if cuda { "CUDA" } else { "CPU" },
                if partial { "partial" } else { "final" },
                text.chars().count(),
                started.elapsed().as_millis()
            ),
        );
        Ok(text)
    }
}

fn free_port() -> Result<u16, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Could not open a local port for speech: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Could not open a local port for speech: {e}"))?
        .port();
    drop(listener);
    Ok(port)
}

/// Extract an official whisper.cpp zip and copy the `Release` folder into the
/// engine's bin directory. Uses Windows' built-in `Expand-Archive`, so Sollstice
/// needs no extra archive library.
async fn expand_and_install_binaries(
    zip: &Path,
    data_dir: &Path,
    cuda: bool,
) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (zip, data_dir, cuda);
        return Err("The local speech engine is available on Windows only.".into());
    }
    #[cfg(windows)]
    {
        let label = if cuda { "cuda" } else { "cpu" };
        let extract_dir = downloads_dir(data_dir).join(format!("extract-{label}"));
        let _ = std::fs::remove_dir_all(&extract_dir);
        std::fs::create_dir_all(&extract_dir)
            .map_err(|e| format!("Could not create the extraction folder: {e}"))?;
        let script =
            "Expand-Archive -LiteralPath $env:SOLLSTICE_ZIP -DestinationPath $env:SOLLSTICE_DEST -Force";
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .env("SOLLSTICE_ZIP", zip)
        .env("SOLLSTICE_DEST", &extract_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
        cmd.creation_flags(0x0800_0000);
        let child = cmd
            .spawn()
            .map_err(|e| format!("Could not start PowerShell to unpack the speech engine: {e}"))?;
        let output = match tokio::time::timeout(Duration::from_secs(240), child.wait_with_output())
            .await
        {
            Ok(Ok(out)) => out,
            Ok(Err(e)) => return Err(format!("Could not unpack the speech engine: {e}")),
            Err(_) => return Err("Unpacking the speech engine took too long. Try again.".into()),
        };
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            let _ = std::fs::remove_dir_all(&extract_dir);
            return Err(format!(
                "Could not unpack the speech engine: {}",
                err.trim().chars().take(200).collect::<String>()
            ));
        }
        let source = find_dir_with_server(&extract_dir).ok_or_else(|| {
            "The speech engine archive did not contain whisper-server.exe.".to_string()
        })?;
        let target = bin_dir(data_dir, cuda);
        let _ = std::fs::remove_dir_all(&target);
        std::fs::create_dir_all(&target)
            .map_err(|e| format!("Could not prepare the speech engine folder: {e}"))?;
        copy_files_flat(&source, &target)?;
        let _ = std::fs::remove_dir_all(&extract_dir);
        if !engine_installed_in(data_dir, cuda) {
            return Err("The speech engine files are incomplete after unpacking.".into());
        }
        Ok(())
    }
}

fn find_dir_with_server(dir: &Path) -> Option<PathBuf> {
    if dir.join("whisper-server.exe").is_file() {
        return Some(dir.to_path_buf());
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_dir_with_server(&path) {
                return Some(found);
            }
        }
    }
    None
}

fn copy_files_flat(source: &Path, target: &Path) -> Result<(), String> {
    let entries = std::fs::read_dir(source)
        .map_err(|e| format!("Could not read the extracted speech engine files: {e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let name = match path.file_name() {
                Some(n) => n,
                None => continue,
            };
            std::fs::copy(&path, target.join(name))
                .map_err(|e| format!("Could not copy a speech engine file: {e}"))?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Transcript verification and cleanup
// ---------------------------------------------------------------------------

/// Stage directions Whisper sometimes emits for silence or background noise.
fn is_non_speech_annotation(inside: &str) -> bool {
    let lower = inside.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    const KEYWORDS: [&str; 24] = [
        "music",
        "applause",
        "laughter",
        "laughing",
        "silence",
        "blank_audio",
        "blank audio",
        "inaudible",
        "noise",
        "static",
        "cough",
        "sigh",
        "beep",
        "beeping",
        "cheer",
        "sound effect",
        "typing",
        "clicking",
        "pause",
        "background",
        "speaking foreign language",
        "foreign language",
        "music playing",
        "singing",
    ];
    KEYWORDS.iter().any(|k| lower.contains(k))
}

fn tidy_spacing(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_was_space = true;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !last_was_space {
                out.push(' ');
            }
            last_was_space = true;
        } else {
            out.push(ch);
            last_was_space = false;
        }
    }
    // "Hello ." -> "Hello." and "Hello ," -> "Hello,".
    for mark in ['.', ',', '?', '!', ';', ':'] {
        let spaced = format!(" {mark}");
        if out.contains(&spaced) {
            out = out.replace(&spaced, &mark.to_string());
        }
    }
    out.trim().to_string()
}

/// Turn raw Whisper output into clean single-line text: drop `[Music]`-style
/// annotations, stray musical notes and repeated whitespace, and keep the
/// speaker's own words and punctuation untouched.
pub fn clean_transcript(raw: &str) -> String {
    let mut kept = String::new();
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '[' || ch == '(' {
            let close = if ch == '[' { ']' } else { ')' };
            // Look ahead for the closing bracket on the same line.
            let mut j = i + 1;
            let mut inside = String::new();
            let mut closed = false;
            while j < chars.len() && j - i <= 48 {
                let c = chars[j];
                if c == close {
                    closed = true;
                    break;
                }
                if c == '[' || c == '(' || c == '\n' {
                    break;
                }
                inside.push(c);
                j += 1;
            }
            if closed && is_non_speech_annotation(&inside) {
                i = j + 1;
                kept.push(' ');
                continue;
            }
        }
        if ch == '♪' || ch == '♫' {
            i += 1;
            continue;
        }
        kept.push(ch);
        i += 1;
    }
    let cleaned = correct_brand_words(&tidy_spacing(&kept));
    // Pure punctuation is noise, not speech.
    if cleaned.chars().all(|c| !c.is_alphanumeric()) {
        return String::new();
    }
    cleaned
}

/// Product-name correction applied to every speech transcript before the rest
/// of the app sees it. Speech-to-text engines write the common word "Solstice";
/// the assistant's name is "Sollstice". The rule matches the whole word in any
/// capitalisation, keeps the surrounding punctuation and leaves an already
/// corrected "Sollstice" untouched, so it is safe to apply more than once.
pub fn correct_brand_words(text: &str) -> String {
    const WORD: &str = "solstice";
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        let before_ok = i == 0 || !chars[i - 1].is_alphanumeric();
        let end = i + WORD.len();
        if before_ok && end <= chars.len() {
            let after_ok = end == chars.len() || !chars[end].is_alphanumeric();
            let candidate: String = chars[i..end]
                .iter()
                .flat_map(|c| c.to_lowercase())
                .collect();
            if after_ok && candidate == WORD {
                out.push_str("Sollstice");
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_registry_has_expected_models() {
        assert_eq!(MODELS.len(), 2);
        let turbo = model_spec("large-v3-turbo").unwrap();
        assert_eq!(turbo.bytes, 574_041_195);
        assert!(turbo.url.ends_with("ggml-large-v3-turbo-q5_0.bin"));
        let small = model_spec("small").unwrap();
        assert_eq!(small.bytes, 190_085_487);
        assert!(model_spec("unknown").is_none());
    }

    #[test]
    fn cleans_non_speech_markers_but_keeps_words() {
        assert_eq!(
            clean_transcript(" Hello Sollstice. Please open the settings window. "),
            "Hello Sollstice. Please open the settings window."
        );
        assert_eq!(clean_transcript("[BLANK_AUDIO]"), "");
        assert_eq!(clean_transcript("(silence)"), "");
        assert_eq!(clean_transcript("♪ music ♪"), "music");
        assert_eq!(clean_transcript("[Music] Hello there."), "Hello there.");
        assert_eq!(
            clean_transcript("Could you summarize the file? [applause] Thanks."),
            "Could you summarize the file? Thanks."
        );
        assert_eq!(clean_transcript("Hello ."), "Hello.");
        assert_eq!(clean_transcript("Hello ,\n world !"), "Hello, world!");
        // Normal parentheses the speaker might say are preserved.
        assert_eq!(
            clean_transcript("Use the command (run_code) to finish."),
            "Use the command (run_code) to finish."
        );
    }

    #[test]
    fn brand_name_is_corrected_in_every_transcript() {
        assert_eq!(correct_brand_words("Solstice"), "Sollstice");
        assert_eq!(correct_brand_words("solstice"), "Sollstice");
        assert_eq!(
            correct_brand_words("open solstice please"),
            "open Sollstice please"
        );
        assert_eq!(
            correct_brand_words("Hey SOLSTICE, what's the time?"),
            "Hey Sollstice, what's the time?"
        );
        assert_eq!(correct_brand_words("\"Solstice.\""), "\"Sollstice.\"");
        assert_eq!(
            correct_brand_words("Solstice's settings"),
            "Sollstice's settings"
        );
        assert_eq!(correct_brand_words("sOlStIcE!"), "Sollstice!");
        assert_eq!(
            correct_brand_words("Line one Solstice.\nLine two solstice?"),
            "Line one Sollstice.\nLine two Sollstice?"
        );
        // Already corrected text and longer words are left alone.
        assert_eq!(correct_brand_words("Sollstice"), "Sollstice");
        assert_eq!(
            correct_brand_words("Sollstice and Sollstice"),
            "Sollstice and Sollstice"
        );
        assert_eq!(
            correct_brand_words("solstices are not solstice-like"),
            "solstices are not Sollstice-like"
        );
        assert_eq!(correct_brand_words(""), "");
        // Applying the rule twice changes nothing.
        let once = correct_brand_words("Hey Solstice, ask Solstice.");
        assert_eq!(once, "Hey Sollstice, ask Sollstice.");
        assert_eq!(correct_brand_words(&once), once);
        // End to end through the transcript cleaner.
        assert_eq!(
            clean_transcript(" Hey Solstice. Open settings. "),
            "Hey Sollstice. Open settings."
        );
        assert_eq!(clean_transcript("[Music] solstice!"), "Sollstice!");
    }

    #[test]
    fn joins_lines_from_multiple_segments() {
        assert_eq!(
            clean_transcript("First sentence.\nSecond sentence.\n"),
            "First sentence. Second sentence."
        );
    }

    #[test]
    fn empty_and_punctuation_only_input_is_empty() {
        assert_eq!(clean_transcript(""), "");
        assert_eq!(clean_transcript("   \n "), "");
        assert_eq!(clean_transcript("..."), "");
    }

    #[test]
    fn status_reports_missing_engine_without_panicking() {
        let dir = std::env::temp_dir().join(format!("sollstice-stt-status-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let engine = SttEngine::new();
        let status = rt.block_on(engine.status(&dir, "large-v3-turbo"));
        assert!(!status.engine_installed);
        assert!(!status.cuda_installed);
        assert!(!status.server_running);
        assert_eq!(status.models.len(), 2);
        assert!(status.models[0].selected);
        assert!(!status.models[0].installed);
        assert!(status.detail.unwrap().contains("not installed"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
