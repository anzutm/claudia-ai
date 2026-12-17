use serde::Serialize;
use std::collections::VecDeque;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::{
    ffi::OsStrExt,
    fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::sync::watch;
use uuid::Uuid;

use crate::config::ActionsConfig;

const EVENT: &str = "claudia://download-changed";
const MIB: u64 = 1024 * 1024;
const MIN_FREE: u64 = 256 * MIB;
const JOB_LIMIT: Duration = Duration::from_secs(30 * 60);
const JOB_HISTORY: usize = 8;
const TITLE_LIMIT: usize = 200;
const OEMBED_LIMIT: usize = 16 * 1024;

#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadQuality {
    #[default]
    Standard,
    UltraHd,
}

impl DownloadQuality {
    fn max_height(self) -> u64 {
        match self {
            Self::Standard => 720,
            Self::UltraHd => 2160,
        }
    }

    fn file_limit(self) -> u64 {
        match self {
            Self::Standard => 512 * MIB,
            Self::UltraHd => 2048 * MIB,
        }
    }

    fn staging_limit(self) -> u64 {
        self.file_limit() * 3
    }

    fn format_selector(self) -> &'static str {
        match self {
            Self::Standard => "bv[height<=720][ext=mp4][vcodec^=avc1]+ba[ext=m4a]/b[height<=720][ext=mp4][vcodec^=avc1]",
            Self::UltraHd => "bv*[height<=2160][vcodec~='^(av01|vp0?9|avc1)']+ba[ext=m4a]/b[height<=2160][ext=mp4]",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRequest {
    video_id: String,
    destination: PathBuf,
    title: Option<String>,
}

impl DownloadRequest {
    fn url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.video_id)
    }

    pub fn summary(&self) -> String {
        format!(
            "{} · MP4 · {}",
            self.title.as_deref().unwrap_or("YouTube video"),
            self.destination.display()
        )
    }

    pub async fn lookup_title(&mut self) {
        self.title = self.fetch_title().await;
    }

    async fn fetch_title(&self) -> Option<String> {
        let client = oembed_client()?;
        let mut response = client
            .get("https://www.youtube.com/oembed")
            .query(&[("url", self.url().as_str()), ("format", "json")])
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if body.len() + chunk.len() > OEMBED_LIMIT {
                return None;
            }
            body.extend_from_slice(&chunk);
        }
        #[derive(serde::Deserialize)]
        struct Metadata {
            title: String,
            author_name: Option<String>,
        }
        let metadata: Metadata = serde_json::from_slice(&body).ok()?;
        display_title(
            &metadata.title,
            topic_artist(metadata.author_name.as_deref()),
        )
    }
}

fn topic_artist(channel: Option<&str>) -> Option<&str> {
    channel?.strip_suffix(" - Topic")
}

fn display_title(raw: &str, artist: Option<&str>) -> Option<String> {
    let title = clean_title(raw)?;
    let Some(artist) = artist.and_then(clean_title) else {
        return Some(title);
    };
    if title.eq_ignore_ascii_case(&artist)
        || [" - ", " – ", " — ", " · "].iter().any(|separator| {
            title
                .split_once(separator)
                .is_some_and(|(prefix, _)| prefix.eq_ignore_ascii_case(&artist))
        })
    {
        return Some(title);
    }
    clean_title(&format!("{artist} - {title}"))
}

fn extracted_title(raw: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Metadata {
        title: String,
        artist: Option<String>,
        track: Option<String>,
        uploader: Option<String>,
    }
    let metadata: Metadata = serde_json::from_str(raw).ok()?;
    let artist = if metadata.track.as_deref() == Some(metadata.title.as_str()) {
        metadata.artist.as_deref()
    } else {
        None
    };
    display_title(
        &metadata.title,
        artist.or_else(|| topic_artist(metadata.uploader.as_deref())),
    )
}

fn clean_title(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                )
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = cleaned[..cleaned.floor_char_boundary(TITLE_LIMIT)].trim_end();
    (!title.is_empty()).then(|| title.to_owned())
}

fn titled_filename(title: &str) -> Option<String> {
    let name = title.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
    let stem = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    (!stem.is_empty()).then(|| format!("{stem}.mp4"))
}

fn destination(config: &ActionsConfig) -> Result<PathBuf, String> {
    let folder = config
        .download_dir
        .as_deref()
        .filter(|dir| !dir.trim().is_empty())
        .map(|dir| PathBuf::from(dir.trim()))
        .or_else(|| dirs::download_dir().map(|dir| dir.join("Claudia")));
    folder
        .filter(|path| {
            path.is_absolute()
                && !path
                    .components()
                    .any(|part| matches!(part, std::path::Component::ParentDir))
        })
        .ok_or_else(|| {
            "Set an absolute download_dir under [actions] in Claudia’s local config.".into()
        })
}

pub fn parse_request(
    text: &str,
    config: &ActionsConfig,
) -> Option<Result<DownloadRequest, String>> {
    let mut words = text.split_whitespace().peekable();
    if words
        .peek()
        .is_some_and(|word| word.trim_end_matches(',').eq_ignore_ascii_case("claudia"))
    {
        words.next();
    }
    if words.peek().is_some_and(|word| {
        word.eq_ignore_ascii_case("tolong") || word.eq_ignore_ascii_case("please")
    }) {
        words.next();
    }
    let verb = words.next()?.to_ascii_lowercase();
    if !matches!(
        verb.as_str(),
        "download" | "unduh" | "downloadkan" | "unduhkan"
    ) {
        return None;
    }
    if words
        .peek()
        .is_some_and(|word| word.eq_ignore_ascii_case("video"))
    {
        words.next();
    }
    Some((|| {
        if !config.enabled {
            return Err("Local actions are disabled.".into());
        }
        let raw = words.next().filter(|_| words.next().is_none()).ok_or(
            "Send one YouTube video link, for example: download https://youtu.be/VIDEO_ID",
        )?;
        let video_id = youtube_id(raw)?;
        Ok(DownloadRequest {
            video_id,
            destination: destination(config)?,
            title: None,
        })
    })())
}

fn youtube_id(raw: &str) -> Result<String, String> {
    const INVALID: &str = "Use an HTTPS link to one YouTube video.";
    if raw.len() > 2048 || raw.contains(['\\', '#']) || raw.chars().any(char::is_control) {
        return Err(INVALID.into());
    }
    let url = reqwest::Url::parse(raw).map_err(|_| INVALID)?;
    let authority = raw
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?']).next().unwrap_or(""));
    if url.scheme() != "https"
        || authority.is_none_or(|value| value.contains(['@', '%']))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err(INVALID.into());
    }
    let candidate = match (url.host_str(), url.path()) {
        (Some("youtu.be"), path) => path.strip_prefix('/').map(str::to_owned),
        (Some("youtube.com" | "www.youtube.com" | "m.youtube.com"), "/watch") => {
            let mut ids = url.query_pairs().filter(|(key, _)| key == "v");
            let id = ids.next().map(|(_, value)| value.into_owned());
            if ids.next().is_some() { None } else { id }
        }
        (Some("youtube.com" | "www.youtube.com" | "m.youtube.com"), path) => {
            path.strip_prefix("/shorts/").map(str::to_owned)
        }
        _ => None,
    };
    candidate
        .filter(|id| {
            id.len() == 11
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        })
        .ok_or_else(|| INVALID.into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Merging,
    Saved,
    Cancelled,
    Failed,
}

#[derive(Clone, Serialize)]
pub struct DownloadSnapshot {
    id: String,
    video_id: String,
    pub status: DownloadStatus,
    revision: u64,
    percent: Option<u8>,
    message: String,
    filename: Option<String>,
    title: Option<String>,
}

struct Job {
    snapshot: DownloadSnapshot,
    destination: Option<PathBuf>,
    cancel: Option<watch::Sender<bool>>,
}

#[derive(Default)]
pub struct Downloads(Mutex<VecDeque<Job>>, AtomicBool);

impl Downloads {
    pub fn list(&self) -> Result<Vec<DownloadSnapshot>, String> {
        let jobs = self
            .0
            .lock()
            .map_err(|_| "Download state is unavailable.")?;
        Ok(jobs.iter().map(|job| job.snapshot.clone()).collect())
    }

    pub fn cancel(&self, id: &str) -> Result<(), String> {
        let jobs = self
            .0
            .lock()
            .map_err(|_| "Download state is unavailable.")?;
        let job = jobs
            .iter()
            .find(|job| job.snapshot.id == id)
            .ok_or("Download not found.")?;
        if let Some(cancel) = &job.cancel {
            cancel.send_replace(true);
        }
        Ok(())
    }

    pub fn dismiss(&self, id: &str) -> Result<(), String> {
        let mut jobs = self
            .0
            .lock()
            .map_err(|_| "Download state is unavailable.")?;
        let Some(pos) = jobs.iter().position(|job| job.snapshot.id == id) else {
            return Ok(());
        };
        if jobs[pos].cancel.is_some() {
            return Err("Cancel the active download before dismissing it.".into());
        }
        jobs.remove(pos);
        Ok(())
    }

    pub fn shutdown(&self) -> Option<bool> {
        let jobs = self.0.lock().ok()?;
        let cancel = jobs.iter().find_map(|job| job.cancel.as_ref())?;
        cancel.send_replace(true);
        Some(!self.1.swap(true, Ordering::AcqRel))
    }

    pub fn has_active(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|jobs| jobs.iter().any(|job| job.cancel.is_some()))
    }

    pub fn saved_folder(&self, id: &str) -> Result<PathBuf, String> {
        let jobs = self
            .0
            .lock()
            .map_err(|_| "Download state is unavailable.")?;
        let folder = jobs
            .iter()
            .find(|job| job.snapshot.id == id && job.snapshot.status == DownloadStatus::Saved)
            .and_then(|job| job.destination.as_ref())
            .ok_or("The completed download was not found.")?;
        if !folder.is_dir() || fs::canonicalize(folder).ok().as_ref() != Some(folder) {
            return Err("The download folder is no longer available.".into());
        }
        Ok(folder.clone())
    }

    pub fn start(
        &self,
        request: DownloadRequest,
        config: &ActionsConfig,
        app: AppHandle,
        quality: DownloadQuality,
    ) -> Result<String, String> {
        if !config.enabled {
            return Err("Local actions are disabled.".into());
        }
        if destination(config)? != request.destination {
            return Err("The download folder changed. Send a new request to review it.".into());
        }
        let (cancel, receiver) = watch::channel(false);
        let id = Uuid::new_v4().to_string();
        let snapshot = DownloadSnapshot {
            id: id.clone(),
            video_id: request.video_id.clone(),
            status: DownloadStatus::Queued,
            revision: 0,
            percent: None,
            message: "Waiting to start…".into(),
            filename: None,
            title: request.title.clone(),
        };
        {
            let mut jobs = self
                .0
                .lock()
                .map_err(|_| "Download state is unavailable.")?;
            if self.1.load(Ordering::Acquire) {
                return Err("Claudia is closing.".into());
            }
            if jobs.iter().any(|job| job.cancel.is_some()) {
                return Err(
                    "A download is already active. Wait for it to finish or cancel it.".into(),
                );
            }
            jobs.push_front(Job {
                snapshot: snapshot.clone(),
                destination: None,
                cancel: Some(cancel),
            });
            jobs.truncate(JOB_HISTORY);
        }
        let _ = app.emit_to("main", EVENT, snapshot);
        let job_id = id.clone();
        tauri::async_runtime::spawn(async move {
            let result = download(&request, &job_id, receiver.clone(), &app, quality).await;
            finish(&app, &job_id, result, *receiver.borrow());
        });
        Ok(id)
    }
}

fn update(app: &AppHandle, id: &str, change: impl FnOnce(&mut Job)) {
    let state = app.state::<Downloads>();
    let snapshot = state.0.lock().ok().and_then(|mut jobs| {
        let job = jobs.iter_mut().find(|job| job.snapshot.id == id)?;
        change(job);
        job.snapshot.revision += 1;
        Some(job.snapshot.clone())
    });
    if let Some(snapshot) = snapshot {
        let _ = app.emit_to("main", EVENT, snapshot);
    }
}

enum DownloadError {
    Cancelled,
    Failed(String),
}

type DownloadResult<T> = Result<T, DownloadError>;

impl From<&str> for DownloadError {
    fn from(message: &str) -> Self {
        Self::Failed(message.into())
    }
}

fn finish(app: &AppHandle, id: &str, result: DownloadResult<(PathBuf, String)>, cancelled: bool) {
    update(app, id, |job| {
        job.snapshot.percent = None;
        match result {
            Ok((folder, filename)) => {
                job.destination = Some(folder);
                job.snapshot.filename = Some(filename);
                job.snapshot.status = DownloadStatus::Saved;
                job.snapshot.message = "Video saved.".into();
            }
            Err(DownloadError::Cancelled) => {
                job.snapshot.status = DownloadStatus::Cancelled;
                job.snapshot.message = "Download cancelled.".into();
            }
            Err(DownloadError::Failed(message)) => {
                job.snapshot.status = if cancelled {
                    DownloadStatus::Cancelled
                } else {
                    DownloadStatus::Failed
                };
                job.snapshot.message = if cancelled {
                    "Download cancelled.".into()
                } else {
                    message
                };
            }
        }
        job.cancel = None;
    });
}

struct Staging(PathBuf, Option<File>);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn oembed_client() -> Option<reqwest::Client> {
    static OEMBED_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(existing) = OEMBED_CLIENT.get() {
        return Some(existing.clone());
    }
    let built = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(4))
        .build()
        .ok()?;
    Some(OEMBED_CLIENT.get_or_init(|| built).clone())
}

fn free_bytes(path: &Path) -> Option<u64> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut data = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // statvfs initializes the output on success without retaining either pointer.
    if unsafe { libc::statvfs(path.as_ptr(), data.as_mut_ptr()) } != 0 {
        return None;
    }
    let data = unsafe { data.assume_init() };
    Some(data.f_bavail.saturating_mul(data.f_frsize))
}

fn staging_bytes(path: &Path) -> std::io::Result<u64> {
    fs::read_dir(path)?.try_fold(0u64, |sum, item| {
        Ok(sum.saturating_add(fs::symlink_metadata(item?.path())?.len()))
    })
}

fn cleanup_stale_staging(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|name| name.strip_prefix(".claudia-download-"))
        else {
            continue;
        };
        if Uuid::parse_str(id).is_err() {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_dir()
            || meta.uid() != unsafe { libc::geteuid() }
            || meta
                .modified()
                .ok()
                .and_then(|time| time.elapsed().ok())
                .is_none_or(|age| age < Duration::from_secs(24 * 60 * 60))
        {
            continue;
        }
        let Ok(lock) = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path.join(".job-lock"))
        else {
            continue;
        };
        if lock.metadata().is_ok_and(|meta| meta.is_file()) && try_lock_file(&lock) {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn try_lock_file(file: &File) -> bool {
    // flock attaches to this descriptor and is released when it closes.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

fn prepare(request: &DownloadRequest, id: &str, quality: DownloadQuality) -> DownloadResult<(PathBuf, Staging, String)> {
    fs::create_dir_all(&request.destination)
        .map_err(|_| "Could not create the download folder.")?;
    let folder = fs::canonicalize(&request.destination)
        .map_err(|_| "Could not resolve the download folder.")?;
    if folder != request.destination {
        return Err("Use a direct folder path for downloads without symlinks.".into());
    }
    cleanup_stale_staging(&folder);
    let required = quality.staging_limit() + MIN_FREE;
    if free_bytes(&folder).is_none_or(|free| free < required) {
        return Err(DownloadError::Failed(format!(
            "The download folder needs at least {:.2} GiB of free space for this quality.",
            required as f64 / (1024 * MIB) as f64
        )));
    }
    let filename = format!("{}.mp4", request.video_id);
    if let Some(name) = request.title.as_deref().and_then(titled_filename)
        && fs::symlink_metadata(folder.join(name)).is_ok()
    {
        return Err("A file with this name already exists in the download folder.".into());
    }
    let stage = folder.join(format!(".claudia-download-{id}"));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&stage)
        .map_err(|_| "Could not create the private download folder.")?;
    let mut stage = Staging(stage, None);
    let lock = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(stage.0.join(".job-lock"))
        .map_err(|_| "Could not lock the private download folder.")?;
    if !try_lock_file(&lock) {
        return Err("Could not lock the private download folder.".into());
    }
    stage.1 = Some(lock);
    Ok((folder, stage, filename))
}

fn executable(name: &str) -> DownloadResult<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|file| {
            fs::metadata(file)
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
        .ok_or_else(|| {
            DownloadError::Failed(format!(
                "Install {name} and make it available to Claudia on PATH."
            ))
        })
}

fn worker(program: &Path, stage: &Path, quality: DownloadQuality) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(stage)
        .process_group(0)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for variable in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "PYTHONPATH",
        "PYTHONHOME",
        "LD_PRELOAD",
        "LD_LIBRARY_PATH",
        "DENO_DIR",
        "DENO_AUTH_TOKENS",
        "CLAUDIA_GEMINI_API_KEY",
        "CLAUDIA_OPENAI_API_KEY",
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
        "OPENAI_API_KEY",
    ] {
        command.env_remove(variable);
    }
    // pre_exec calls only the async-signal-safe setrlimit syscall in the child.
    let file_limit = quality.file_limit();
    unsafe {
        command.pre_exec(move || {
            let limit = libc::rlimit {
                rlim_cur: file_limit,
                rlim_max: file_limit,
            };
            if libc::setrlimit(libc::RLIMIT_FSIZE, &limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

async fn stop_worker(child: &mut Child) {
    if let Some(pid) = child.id().and_then(|id| i32::try_from(id).ok()) {
        // The PID identifies our still-unreaped child and its private process group.
        unsafe {
            libc::killpg(pid, libc::SIGKILL);
        }
    }
    let _ = child.wait().await;
}

async fn read_lines(
    mut reader: impl AsyncRead + Unpin,
    mut report: impl FnMut(&str),
) -> std::io::Result<()> {
    let mut buf = [0; 4096];
    let mut line = Vec::new();
    let mut oversized = false;
    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            if !oversized && !line.is_empty() {
                report(&String::from_utf8_lossy(&line));
            }
            return Ok(());
        }
        for &byte in &buf[..n] {
            if byte == b'\n' {
                if !oversized {
                    report(String::from_utf8_lossy(&line).trim_end_matches('\r'));
                }
                oversized = false;
                line.clear();
            } else if line.len() < 8192 {
                line.push(byte);
            } else {
                oversized = true;
            }
        }
    }
}

fn classify_error(line: &str) -> Option<&'static str> {
    let line = line.to_ascii_lowercase();
    if line.contains("no space left")
        || line.contains("file size limit")
        || line.contains("larger than max-filesize")
    {
        Some("The download exceeded its disk or file size limit.")
    } else if line.contains("challenge solver")
        || line.contains("javascript runtime")
        || line.contains("nsig")
        || line.contains("signature solving")
    {
        Some(
            "YouTube requires a supported Deno and yt-dlp EJS installation. Check your local setup.",
        )
    } else if line.contains("sign in")
        || line.contains("unavailable")
        || line.contains("private video")
        || line.contains("not meet the match filter")
        || line.contains("members-only")
    {
        Some(
            "This video is unavailable or requires access outside the public-video download scope.",
        )
    } else if line.contains("requested format") {
        Some("No compatible MP4 video and audio are available for this quality.")
    } else if line.contains("timed out")
        || line.contains("unable to download")
        || line.contains("connection")
    {
        Some("The download could not reach YouTube. Check your connection and try again.")
    } else {
        None
    }
}

fn guarded_filesystem(stage: &Path, quality: DownloadQuality) -> DownloadResult<()> {
    if staging_bytes(stage).is_ok_and(|size| size <= quality.staging_limit())
        && free_bytes(stage).is_some_and(|free| free >= MIN_FREE)
    {
        Ok(())
    } else {
        Err("The download exceeded the staging limit or the disk is nearly full.".into())
    }
}

async fn await_worker(
    child: &mut Child,
    stage: &Path,
    cancel: &mut watch::Receiver<bool>,
    deadline: tokio::time::Instant,
    quality: DownloadQuality,
) -> DownloadResult<bool> {
    let mut disk_check = tokio::time::interval(Duration::from_secs(1));
    let outcome = loop {
        tokio::select! {
            biased;
            _ = cancel.wait_for(|value| *value) => break Err(DownloadError::Cancelled),
            result = child.wait() => {
                break result.map(|status| status.success()).map_err(|_| "Could not wait for the download tool.".into());
            },
            _ = tokio::time::sleep_until(deadline) => break Err("The download timed out.".into()),
            _ = disk_check.tick() => if let Err(err) = guarded_filesystem(stage, quality) { break Err(err); },
        }
    };
    if outcome.is_err() {
        stop_worker(child).await;
    }
    outcome
}

fn progress_value(raw: &str) -> Option<u8> {
    let (downloaded, total) = raw.split_once('/')?;
    let bytes = downloaded.parse::<u64>().ok()?;
    let total = total.parse::<u64>().ok()?;
    bytes
        .saturating_mul(100)
        .checked_div(total)
        .map(|value| value.min(99) as u8)
}

async fn download(
    request: &DownloadRequest,
    id: &str,
    mut cancel: watch::Receiver<bool>,
    app: &AppHandle,
    quality: DownloadQuality,
) -> DownloadResult<(PathBuf, String)> {
    if *cancel.borrow() {
        return Err(DownloadError::Cancelled);
    }
    let yt = executable("yt-dlp")?;
    let ffmpeg = executable("ffmpeg")?;
    let ffprobe = executable("ffprobe")?;
    let deno = executable("deno")?;
    let (folder, stage, file_name) = prepare(request, id, quality)?;
    let deadline = tokio::time::Instant::now() + JOB_LIMIT;
    let mut cmd = worker(&yt, &stage.0, quality);
    if matches!(quality, DownloadQuality::UltraHd) {
        cmd.args(["--format-sort-force", "--format-sort", "height,fps"]);
    }
    cmd.args([
        "--ignore-config",
        "--no-plugin-dirs",
        "--no-remote-components",
        "--no-js-runtimes",
        "--no-cookies",
        "--no-cookies-from-browser",
        "--use-extractors",
        "youtube",
        "--no-playlist",
        "--no-simulate",
        "--no-overwrites",
        "--match-filters",
        "!is_live & !is_upcoming & !was_live & availability=public",
        "--no-cache-dir",
        "--socket-timeout",
        "15",
        "--retries",
        "2",
        "--fragment-retries",
        "2",
        "--max-filesize",
        &format!("{}M", quality.file_limit() / MIB),
        "--newline",
        "--progress",
        "--progress-delta",
        "1",
        "--progress-template",
        "download:CLAUDIA_PROGRESS:%(progress.downloaded_bytes)s/%(progress.total_bytes)s",
        "--progress-template",
        "postprocess:CLAUDIA_MERGE",
        "--print",
        "after_move:CLAUDIA_SAVED:%(filepath)s",
        "--print",
        "before_dl:CLAUDIA_TITLE:%(.{title,artist,track,uploader})j",
        "-f",
        quality.format_selector(),
        "--merge-output-format",
        "mp4",
        "--ffmpeg-location",
    ])
    .arg(&ffmpeg)
    .arg("--js-runtimes")
    .arg(format!("deno:{}", deno.display()))
    .arg("--output")
    .arg(&file_name)
    .arg("--")
    .arg(request.url());
    let mut child = cmd.spawn().map_err(|_| "Could not start yt-dlp.")?;
    let stdout = child
        .stdout
        .take()
        .ok_or("Download output is unavailable.")?;
    let stderr = child
        .stderr
        .take()
        .ok_or("Download diagnostics are unavailable.")?;
    update(app, id, |job| {
        job.snapshot.status = DownloadStatus::Downloading;
        job.snapshot.message = "Downloading video…".into();
    });

    let progress_app = app.clone();
    let progress_id = id.to_owned();
    let expected = stage.0.join(&file_name);
    let expected_output = expected.clone();
    let preview_title = request.title.clone();
    let output_task = tokio::spawn(async move {
        let mut confirmed_path = false;
        let mut title = preview_title;
        let mut merging = false;
        let mut last_progress = Instant::now() - Duration::from_secs(2);
        read_lines(stdout, |line| {
            if let Some(path) = line.strip_prefix("CLAUDIA_SAVED:") {
                let path = Path::new(path);
                confirmed_path = path == expected_output
                    || (!path.is_absolute()
                        && path.components().count() == 1
                        && path.file_name() == expected_output.file_name());
            } else if let Some(raw) = line.strip_prefix("CLAUDIA_TITLE:") {
                if let Some(extracted) = extracted_title(raw)
                    && title.as_ref() != Some(&extracted)
                {
                    title = Some(extracted);
                    update(&progress_app, &progress_id, |job| job.snapshot.title = title.clone());
                }
            } else if line == "CLAUDIA_MERGE" && !merging {
                merging = true;
                update(&progress_app, &progress_id, |job| {
                    job.snapshot.status = DownloadStatus::Merging;
                    job.snapshot.percent = None;
                    job.snapshot.message = "Preparing MP4…".into();
                });
            } else if !merging
                && last_progress.elapsed() >= Duration::from_secs(1)
                && let Some(raw) = line.strip_prefix("CLAUDIA_PROGRESS:")
            {
                last_progress = Instant::now();
                update(&progress_app, &progress_id, |job| {
                    job.snapshot.percent = progress_value(raw)
                });
            }
        })
        .await?;
        Ok::<_, std::io::Error>((confirmed_path, title))
    });
    let error_task = tokio::spawn(async move {
        let mut message = None;
        read_lines(stderr, |line| {
            if let Some(error) = classify_error(line) {
                message = Some(error);
            }
        })
        .await?;
        Ok::<_, std::io::Error>(message)
    });

    let success = await_worker(&mut child, &stage.0, &mut cancel, deadline, quality).await;
    let (confirmed, title) = finish_reader(output_task).await.unwrap_or_default();
    let diagnostic = finish_reader(error_task).await.flatten();
    if !success? || !confirmed {
        return Err(diagnostic
            .unwrap_or(
                "No complete video was produced. Check the link and your yt-dlp installation.",
            )
            .into());
    }
    guarded_filesystem(&stage.0, quality)?;
    let meta = fs::symlink_metadata(&expected).map_err(|_| "The downloaded file is missing.")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > quality.file_limit() {
        return Err("The downloaded file is invalid or exceeds the size limit for this quality.".into());
    }
    verify_video(&ffprobe, &stage.0, &expected, &mut cancel, deadline, quality).await?;
    let file_name = title
        .as_deref()
        .and_then(titled_filename)
        .unwrap_or_else(|| format!("YouTube video - {}.mp4", request.video_id));
    {
        let state = app.state::<Downloads>();
        let jobs = state
            .0
            .lock()
            .map_err(|_| "Download state is unavailable.")?;
        // Cancel and publish share the same lock. A cancellation arriving after
        // the atomic link cannot remove a file already published.
        if *cancel.borrow() {
            return Err(DownloadError::Cancelled);
        }
        if !jobs.iter().any(|job| job.snapshot.id == id) {
            return Err("Download state is unavailable.".into());
        }
        if fs::canonicalize(&stage.0).ok().as_ref() != Some(&stage.0) {
            return Err("The download folder changed while the job was running.".into());
        }
        fs::set_permissions(&expected, fs::Permissions::from_mode(0o600))
            .map_err(|_| "Could not protect the downloaded file.")?;
        publish(&expected, &folder.join(&file_name))?;
    }
    Ok((folder, file_name))
}

async fn finish_reader<T>(mut task: tokio::task::JoinHandle<std::io::Result<T>>) -> Option<T> {
    match tokio::time::timeout(Duration::from_secs(2), &mut task).await {
        Ok(Ok(Ok(value))) => Some(value),
        Err(_) => {
            task.abort();
            None
        }
        _ => None,
    }
}

fn publish(source: &Path, destination: &Path) -> DownloadResult<()> {
    fs::hard_link(source, destination).map_err(|err| {
        if err.kind() == std::io::ErrorKind::AlreadyExists {
            "A file with this name already exists in the download folder.".into()
        } else {
            "Could not save the video without overwriting files. Try a local Linux filesystem."
                .into()
        }
    })
}

async fn verify_video(
    program: &Path,
    stage: &Path,
    path: &Path,
    cancel: &mut watch::Receiver<bool>,
    deadline: tokio::time::Instant,
    quality: DownloadQuality,
) -> DownloadResult<()> {
    let mut cmd = worker(program, stage, quality);
    cmd.args([
        "-v",
        "error",
        "-show_entries",
        "stream=codec_type,height:format=format_name",
        "-of",
        "json",
    ])
    .arg(path)
    .stderr(Stdio::null());
    let mut child = cmd
        .spawn()
        .map_err(|_| "Could not inspect the final MP4.")?;
    let output = child
        .stdout
        .take()
        .ok_or("Could not inspect the final MP4.")?;
    let reader = tokio::spawn(async move {
        let mut buf = Vec::new();
        output.take(16 * 1024).read_to_end(&mut buf).await?;
        Ok(buf)
    });
    let deadline = deadline.min(tokio::time::Instant::now() + Duration::from_secs(15));
    let success = await_worker(&mut child, stage, cancel, deadline, quality).await;
    let data = finish_reader(reader).await;
    if !success? || !data.as_deref().is_some_and(|raw| valid_video(raw, quality)) {
        return Err("The result was not a verified MP4 with video and audio within the selected resolution.".into());
    }
    Ok(())
}

fn valid_video(raw: &[u8], quality: DownloadQuality) -> bool {
    let Ok(data) = serde_json::from_slice::<serde_json::Value>(raw) else {
        return false;
    };
    data["format"]["format_name"]
        .as_str()
        .is_some_and(|name| name.split(',').any(|part| part == "mp4"))
        && data["streams"].as_array().is_some_and(|streams| {
            let audio = streams.iter().any(|stream| stream["codec_type"] == "audio");
            let mut video = streams
                .iter()
                .filter(|stream| stream["codec_type"] == "video")
                .peekable();
            audio
                && video.peek().is_some()
                && video.all(|stream| {
                    stream["height"]
                        .as_u64()
                        .is_some_and(|height| (1..=quality.max_height()).contains(&height))
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_title_uses_artist_in_preview_and_filename() {
        let title = display_title("options", topic_artist(Some("kuiper - Topic"))).unwrap();
        assert_eq!(title, "kuiper - options");
        assert_eq!(
            titled_filename(&title).as_deref(),
            Some("kuiper - options.mp4")
        );
        assert_eq!(
            extracted_title(r#"{"title":"options","artist":"kuiper","track":"options","uploader":"kuiper - Topic"}"#).as_deref(),
            Some(title.as_str())
        );
        assert_eq!(
            extracted_title(r#"{"title":"Artist - Song (Official Video)","artist":"Artist","track":"Song","uploader":"Artist - Topic"}"#).as_deref(),
            Some("Artist - Song (Official Video)")
        );
        assert_eq!(
            extracted_title(r#"{"title":"How I edit videos","uploader":"Example"}"#).as_deref(),
            Some("How I edit videos")
        );
    }

    #[test]
    fn title_replaces_url_and_stays_inside_destination() {
        let title = clean_title("  ../日本語 | Video 🎬\u{202e}  ").unwrap();
        let request = DownloadRequest {
            video_id: "YE7VzlLtp-4".into(),
            destination: "/tmp/downloads".into(),
            title: Some(title.clone()),
        };
        assert!(!request.summary().contains("https://"));
        assert!(request.summary().contains(&title));
        let filename = titled_filename(&title).unwrap();
        assert_eq!(filename, "-日本語 - Video 🎬.mp4");
        assert_eq!(Path::new(&filename).components().count(), 1);
        assert!(titled_filename("...").is_none());
        let long = clean_title(&"🎬".repeat(300)).unwrap();
        assert!(titled_filename(&long).unwrap().len() <= 204);
    }

    #[test]
    fn accepts_only_explicit_commands_with_one_canonical_youtube_video() {
        let config = ActionsConfig {
            download_dir: Some("/tmp/downloads".into()),
            ..ActionsConfig::default()
        };
        for link in [
            "https://youtu.be/YE7VzlLtp-4?si=ignored",
            "https://www.youtube.com/watch?v=YE7VzlLtp-4&list=PL_test",
            "https://m.youtube.com/shorts/YE7VzlLtp-4",
        ] {
            let request = parse_request(&format!("Claudia, tolong unduh video {link}"), &config)
                .unwrap()
                .unwrap();
            assert_eq!(request.url(), "https://www.youtube.com/watch?v=YE7VzlLtp-4");
            assert_eq!(request.destination, Path::new("/tmp/downloads"));
        }
        for input in [
            "unduh http://youtu.be/YE7VzlLtp-4",
            "unduh https://www.youtube.com.example.org/watch?v=YE7VzlLtp-4",
            "unduh https://evil.example@youtube.com/watch?v=YE7VzlLtp-4",
            "unduh https://youtube.com:8443/watch?v=YE7VzlLtp-4",
            "unduh https://youtube.com/watch?v=YE7VzlLtp-4&v=anotherone2",
            "unduh https://youtube.com/playlist?list=anything",
            "unduh https://youtu.be/YE7VzlLtp-4 https://youtu.be/YE7VzlLtp-4",
            "unduh https://youtu.be/-bad",
        ] {
            assert!(parse_request(input, &config).unwrap().is_err(), "{input}");
        }
        assert!(parse_request("jangan unduh https://youtu.be/YE7VzlLtp-4", &config).is_none());
        assert!(parse_request("> unduh https://youtu.be/YE7VzlLtp-4", &config).is_none());
        assert!(
            parse_request(
                "unduh https://youtu.be/YE7VzlLtp-4",
                &ActionsConfig {
                    enabled: false,
                    ..config
                }
            )
            .unwrap()
            .is_err()
        );
    }

    #[test]
    fn download_can_never_use_a_saved_permission() {
        let config = ActionsConfig {
            always_allowed_actions: vec![" DOWNload_youtube ".into()],
            ..ActionsConfig::default()
        };
        assert!(!config.is_always_allowed("download_youtube"));
    }

    #[test]
    fn publish_is_atomic_and_refuses_to_overwrite() {
        let stage = Staging(std::env::temp_dir().join(Uuid::new_v4().to_string()), None);
        fs::create_dir(&stage.0).unwrap();
        let source = stage.0.join("job.mp4");
        let output = stage.0.join("out.mp4");
        fs::write(&source, "new").unwrap();
        fs::write(&output, "old").unwrap();
        assert!(publish(&source, &output).is_err());
        assert_eq!(fs::read_to_string(&output).unwrap(), "old");
        fs::remove_file(&output).unwrap();
        assert!(publish(&source, &output).is_ok());
        fs::remove_file(&source).unwrap();
        assert_eq!(fs::read_to_string(&output).unwrap(), "new");
    }

    #[tokio::test]
    async fn cancellation_does_not_wait_for_worker_output() {
        let stage = Staging(std::env::temp_dir().join(Uuid::new_v4().to_string()), None);
        fs::create_dir(&stage.0).unwrap();
        let quality = DownloadQuality::Standard;
        let mut child = worker(Path::new("/usr/bin/sleep"), &stage.0, quality)
            .arg("30")
            .spawn()
            .unwrap();
        let (signal, mut cancel) = watch::channel(false);
        signal.send_replace(true);
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            await_worker(
                &mut child,
                &stage.0,
                &mut cancel,
                tokio::time::Instant::now() + Duration::from_secs(30),
                quality,
            ),
        )
        .await
        .unwrap();
        assert!(matches!(result, Err(DownloadError::Cancelled)));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn final_probe_requires_video_within_limit_and_audio() {
        use DownloadQuality::{Standard, UltraHd};
        let probe = |height, quality| {
            let video = format!(
                r#"{{"format":{{"format_name":"mov,mp4"}},"streams":[{{"codec_type":"video","height":{height}}},{{"codec_type":"audio"}}]}}"#
            );
            valid_video(video.as_bytes(), quality)
        };
        assert!(probe(720, Standard));
        assert!(!probe(1080, Standard));
        assert!(probe(1080, UltraHd));
        assert!(probe(2160, UltraHd));
        assert!(!probe(4320, UltraHd));
        assert!(!valid_video(
            br#"{"format":{"format_name":"mp4"},"streams":[{"codec_type":"video","height":720}]}"#,
            UltraHd,
        ));
        assert_eq!(progress_value("99/100"), Some(99));
        assert_eq!(progress_value("200/100"), Some(99));
        assert_eq!(progress_value("100/NA"), None);
    }

    #[test]
    fn dismiss_removes_finished_jobs_and_blocks_active_jobs() {
        let downloads = Downloads::default();
        let (tx, _rx) = watch::channel(false);
        {
            let mut jobs = downloads.0.lock().unwrap();
            jobs.push_back(Job {
                snapshot: DownloadSnapshot {
                    id: "active-1".into(),
                    video_id: "dQw4w9WgXcQ".into(),
                    status: DownloadStatus::Downloading,
                    revision: 1,
                    percent: Some(50),
                    message: "Downloading…".into(),
                    filename: None,
                    title: None,
                },
                destination: None,
                cancel: Some(tx),
            });
            jobs.push_back(Job {
                snapshot: DownloadSnapshot {
                    id: "done-1".into(),
                    video_id: "dQw4w9WgXcQ".into(),
                    status: DownloadStatus::Saved,
                    revision: 2,
                    percent: None,
                    message: "Video saved.".into(),
                    filename: Some("demo.mp4".into()),
                    title: Some("Demo".into()),
                },
                destination: None,
                cancel: None,
            });
        }

        assert!(downloads.dismiss("active-1").is_err());
        downloads.dismiss("done-1").unwrap();
        // Dismissing a missing or already-dismissed job is idempotent.
        downloads.dismiss("done-1").unwrap();

        let remaining = downloads.list().unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, "active-1");
    }
}
