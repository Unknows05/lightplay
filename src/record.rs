//! Screen, camera and sound recording, done by `ffmpeg`.
//!
//! A recording runs in its own process (`lightplay --record screen`), so it goes
//! on whether it was started from the window, the icon near the clock or a key,
//! and whatever happens to the others. They share three small files: a lock that
//! is held while recording, a "stop" file to ask it to end, and a note of the result.

use crate::settings::{home, Settings};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CAMERA: &str = "/dev/video0";
/// Size of the small live picture.
pub const VIEW: [usize; 2] = [640, 360];

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Source {
    Screen,
    Camera,
    Sound,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Screen => "screen",
            Source::Camera => "camera",
            Source::Sound => "sound",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Sounds {
    pub microphone: bool,
    pub computer: bool,
}

/// Tests use made-up pictures and sound, so no real camera or microphone is opened.
fn fake() -> bool {
    std::env::var_os("LIGHTPLAY_FAKE_INPUTS").is_some()
}

fn video_input(source: Source, display: &str, rate: &str) -> Vec<String> {
    let text = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
    if fake() {
        let pattern = if source == Source::Screen { "testsrc2=size=1280x720" } else { "smptebars=size=1280x720" };
        return text(&["-re", "-f", "lavfi", "-i", &format!("{pattern}:rate={rate}")]);
    }
    match source {
        Source::Screen => text(&["-thread_queue_size", "1024", "-f", "x11grab", "-framerate", rate, "-i", display]),
        _ => text(&["-thread_queue_size", "1024", "-f", "v4l2", "-input_format", "mjpeg", "-framerate", "30",
            "-video_size", "1280x720", "-ts", "abs", "-i", CAMERA]),
    }
}

fn audio_input(device: &str) -> Vec<String> {
    let list: &[&str] = if fake() {
        &["-re", "-f", "lavfi", "-i", "sine=frequency=300"]
    } else {
        &["-thread_queue_size", "1024", "-f", "pulse", "-name", "lightplay", "-i", device]
    };
    list.iter().map(|s| s.to_string()).collect()
}

/// Output options that keep one file holding the newest small picture.
/// No "-y" here: it counts for the whole command and clashes with the recording's "-n".
fn view_output(file: &Path) -> Vec<String> {
    let [w, h] = VIEW;
    let filter = format!("fps=8,scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:-1:-1");
    ["-map", "0:v", "-an", "-vf", &filter, "-c:v", "rawvideo", "-pix_fmt", "rgba", "-f", "image2", "-update", "1",
        "-atomic_writing", "1"]
        .iter()
        .map(|s| s.to_string())
        .chain([file.to_string_lossy().into_owned()])
        .collect()
}

/// The ffmpeg arguments for one recording. `view` also writes the small live picture.
fn arguments(source: Source, sounds: Sounds, display: &str, quality: u8, view: Option<&Path>, file: &str) -> Vec<String> {
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostats"].map(String::from).to_vec();
    let video = usize::from(source != Source::Sound);
    if video == 1 {
        args.extend(video_input(source, display, "30"));
    }
    let mut audio = 0;
    for (wanted, device) in [(sounds.microphone, "default"), (sounds.computer, "@DEFAULT_MONITOR@")] {
        if wanted {
            args.extend(audio_input(device));
            audio += 1;
        }
    }
    let mut add = |list: &[&str]| args.extend(list.iter().map(|s| s.to_string()));
    if audio == 2 {
        let mix = format!("[{}:a][{}:a]amix=inputs=2:normalize=0[sound]", video, video + 1);
        add(&["-filter_complex", &mix]);
    }
    if video == 1 {
        // Small, Good, Best. H.264 needs an even width and height.
        let (crf, shrink) = match quality {
            0 => ("28", "scale='min(1280,iw)':-2,"),
            2 => ("18", ""),
            _ => ("23", ""),
        };
        let filter = format!("{shrink}crop=trunc(iw/2)*2:trunc(ih/2)*2");
        add(&["-map", "0:v", "-vf", &filter, "-c:v", "libx264", "-preset", "veryfast", "-crf", crf,
            "-pix_fmt", "yuv420p",
            // A keyframe every 2 seconds, so a crash loses very little.
            "-g", "60"]);
    }
    match audio {
        0 => {}
        1 => add(&["-map", &format!("{video}:a")]),
        _ => add(&["-map", "[sound]"]),
    }
    if audio > 0 {
        add(&["-c:a", "aac", "-b:a", "160k"]);
    }
    // Written in pieces, so the file stays playable even if something crashes.
    add(&["-movflags", "+frag_keyframe+empty_moov+default_base_moof", "-n", file]);
    // the made-up inputs never end by themselves, so both outputs stop with "q"
    if let Some(view) = view {
        args.extend(view_output(view));
    }
    args
}

fn shared(name: &str) -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(name)
}

/// Where the newest small picture is written.
pub fn view_file() -> PathBuf {
    shared("lightplay-view.rgba")
}

fn lock_file() -> PathBuf {
    shared("lightplay-record.lock")
}

fn state_file() -> PathBuf {
    shared("lightplay-record.json")
}

fn stop_file() -> PathBuf {
    shared("lightplay-record.stop")
}

fn done_file() -> PathBuf {
    shared("lightplay-record.done")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The recording that is running now.
#[derive(Serialize, Deserialize, Clone)]
pub struct Active {
    pub source: Source,
    started: u64,
    /// the file being written
    #[serde(default)]
    pub file: PathBuf,
}

impl Active {
    pub fn seconds(&self) -> f64 {
        now().saturating_sub(self.started) as f64
    }
}

/// How the last recording ended.
#[derive(Serialize, Deserialize)]
pub struct Done {
    pub file: Option<PathBuf>,
    pub problem: String,
}

fn take_lock() -> Option<File> {
    let file = OpenOptions::new().write(true).create(true).truncate(false).open(lock_file()).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// Is something being recorded right now?
pub fn active() -> Option<Active> {
    if take_lock().is_some() {
        return None; // nobody holds it
    }
    let found = std::fs::read(state_file()).ok().and_then(|b| serde_json::from_slice(&b).ok());
    Some(found.unwrap_or(Active { source: Source::Screen, started: now(), file: PathBuf::new() }))
}

pub fn stop() {
    let _ = File::create(stop_file());
}

/// When the last result was written, and what it says.
pub fn last_done() -> Option<(SystemTime, Done)> {
    let when = std::fs::metadata(done_file()).ok()?.modified().ok()?;
    let done = serde_json::from_slice(&std::fs::read(done_file()).ok()?).ok()?;
    Some((when, done))
}

/// Why this cannot be recorded, if it cannot.
pub fn refuse(source: Source, sounds: Sounds) -> Option<String> {
    if !crate::platform::LINUX_EXTRAS {
        return Some("Recording is only available on Linux for now".into());
    }
    if source == Source::Sound && !sounds.microphone && !sounds.computer {
        return Some("Turn on the microphone or computer sound first".into());
    }
    if fake() {
        return None;
    }
    let display = std::env::var("DISPLAY").unwrap_or_default();
    if source == Source::Screen && (display.is_empty() || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|w| !w.is_empty())) {
        return Some("Screen recording needs an X11 (Xorg) desktop session".into());
    }
    if source == Source::Camera && !Path::new(CAMERA).exists() {
        return Some("No camera found".into());
    }
    None
}

/// Start the separate recording process.
pub fn start(source: Source) -> Result<(), String> {
    let settings = Settings::load();
    let sounds = Sounds { microphone: settings.record_microphone, computer: settings.record_computer };
    if let Some(why) = refuse(source, sounds) {
        return Err(why);
    }
    if active().is_some() {
        return Err("Already recording".into());
    }
    let _ = std::fs::remove_file(stop_file());
    let exe = crate::platform::app_path().ok_or("Cannot find LightPlay")?;
    let mut command = std::process::Command::new(exe);
    command.args(["--record", source.name()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let child = crate::platform::quiet(command).spawn().map_err(|e| format!("Cannot start recording: {e}"))?;
    std::thread::spawn(move || {
        let mut child = child;
        child.wait()
    });
    Ok(())
}

/// The key and the icon near the clock: start a screen recording, or stop whatever runs.
pub fn toggle() -> Result<(), String> {
    // two presses in a row must not start and stop at once
    let stamp = shared("lightplay-record.press");
    if std::fs::metadata(&stamp).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_millis(1200))) {
        return Ok(());
    }
    let _ = File::create(stamp);
    if active().is_some() {
        stop();
        Ok(())
    } else {
        start(Source::Screen)
    }
}

/// Local time as "2026-01-31 14.05.09", for file names.
fn timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H.%M.%S").to_string()
}

fn new_file(source: Source) -> std::io::Result<PathBuf> {
    let (folder, title, ext) = match source {
        Source::Screen => ("Videos", "Screen", "mp4"),
        Source::Camera => ("Videos", "Camera", "mp4"),
        Source::Sound => ("Music", "Sound", "m4a"),
    };
    let dir = home().join(folder).join("lightplay");
    std::fs::create_dir_all(&dir)?;
    let stamp = timestamp();
    let mut path = dir.join(format!("{title} {stamp}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{title} {stamp} ({n}).{ext}"));
        n += 1;
    }
    Ok(path)
}

/// Start ffmpeg so that it ends if this process dies. Call from a thread that lives on.
fn spawn_ffmpeg(args: &[String], stdout: Stdio, errors: Stdio) -> std::io::Result<Child> {
    let mut command = crate::platform::tool("ffmpeg");
    command.args(args).stdin(Stdio::piped()).stdout(stdout).stderr(errors);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: only calls prctl between fork and exec
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGINT);
                Ok(())
            });
        }
    }
    command.spawn()
}

fn record_to_file(source: Source) -> Result<PathBuf, String> {
    let settings = Settings::load();
    let sounds = Sounds { microphone: settings.record_microphone, computer: settings.record_computer };
    if let Some(why) = refuse(source, sounds) {
        return Err(why);
    }
    let file = new_file(source).map_err(|e| format!("Cannot create the recording folder: {e}"))?;
    let cache = home().join(".cache/lightplay");
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let log = cache.join("record.log");
    let errors = File::create(&log).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(view_file());
    let view = (source == Source::Camera).then(view_file);
    let display = std::env::var("DISPLAY").unwrap_or_default();
    let args = arguments(source, sounds, &display, settings.record_quality, view.as_deref(), &file.to_string_lossy());
    let mut child = spawn_ffmpeg(&args, Stdio::null(), Stdio::from(errors)).map_err(|e| format!("Cannot start ffmpeg: {e}"))?;

    let state = Active { source, started: now(), file: file.clone() };
    let _ = std::fs::write(state_file(), serde_json::to_vec(&state).unwrap_or_default());
    let mut awake = crate::awake::Awake::for_copying();
    awake.set(true);

    let mut asked: Option<Instant> = None;
    let success = loop {
        if asked.is_none() && stop_file().exists() {
            asked = Some(Instant::now());
            if let Some(mut input) = child.stdin.take() {
                let _ = input.write_all(b"q");
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if asked.is_some_and(|t| t.elapsed() > Duration::from_secs(8)) {
                    let _ = child.kill();
                }
            }
            Err(e) => return Err(e.to_string()),
        }
        std::thread::sleep(Duration::from_millis(150));
    };
    let saved = std::fs::metadata(&file).is_ok_and(|m| m.len() > 0);
    if saved && (success || asked.is_some()) {
        return Ok(file);
    }
    let text = std::fs::read_to_string(&log).unwrap_or_default();
    Err(text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ffmpeg stopped unexpectedly").to_string())
}

/// `lightplay --record screen`: record until asked to stop, then say how it went.
pub fn run(source: &str) {
    let source = match source {
        "camera" => Source::Camera,
        "sound" => Source::Sound,
        _ => Source::Screen,
    };
    let Some(_lock) = take_lock() else { return };
    let result = record_to_file(source);
    let (file, problem) = match result {
        Ok(file) => (Some(file), String::new()),
        Err(why) => (None, why),
    };
    let text = match &file {
        Some(f) => format!("Saved {}", f.file_name().unwrap_or_default().to_string_lossy()),
        None => format!("Recording failed: {problem}"),
    };
    let _ = std::fs::write(done_file(), serde_json::to_vec(&Done { file, problem }).unwrap_or_default());
    let _ = std::fs::remove_file(stop_file());
    let _ = std::fs::remove_file(state_file());
    let _ = std::fs::remove_file(view_file());
    // only now: a message shown earlier would be part of the recording
    let _ = std::process::Command::new("notify-send").args(["-a", "LightPlay", "-i", "lightplay", "LightPlay", &text]).status();
}

/// A live picture before recording. Stops (and frees the camera) when dropped.
pub struct Preview {
    child: Child,
    pub source: Source,
}

impl Preview {
    pub fn start(source: Source) -> Option<Self> {
        if refuse(source, Sounds { microphone: true, computer: false }).is_some() {
            return None;
        }
        let _ = std::fs::remove_file(view_file());
        let display = std::env::var("DISPLAY").unwrap_or_default();
        let mut args: Vec<String> = ["-hide_banner", "-loglevel", "quiet", "-nostats"].map(String::from).to_vec();
        args.extend(video_input(source, &display, if source == Source::Screen { "5" } else { "30" }));
        args.extend(view_output(&view_file()));
        spawn_ffmpeg(&args, Stdio::null(), Stdio::null()).ok().map(|child| Preview { child, source })
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.child.kill();
        // wait, so the camera is free before anything else asks for it
        let _ = self.child.wait();
    }
}

/// How loud the microphone is, from 0 to 1. The microphone is released on drop.
pub struct Meter {
    child: Child,
    level: std::sync::Arc<std::sync::atomic::AtomicU32>,
}

impl Meter {
    pub fn start() -> Option<Self> {
        use std::sync::atomic::Ordering;
        let mut args: Vec<String> = ["-hide_banner", "-loglevel", "quiet", "-nostats"].map(String::from).to_vec();
        args.extend(audio_input("default"));
        args.extend(["-ac", "1", "-ar", "8000", "-f", "s16le", "-"].map(String::from));
        let mut child = spawn_ffmpeg(&args, Stdio::piped(), Stdio::null()).ok()?;
        let mut sound = child.stdout.take()?;
        let level = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let heard = level.clone();
        std::thread::spawn(move || {
            use std::io::Read;
            let mut piece = [0; 1600]; // a tenth of a second
            while sound.read_exact(&mut piece).is_ok() {
                let peak = piece.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs()).max().unwrap_or(0);
                heard.store(u32::from(peak), Ordering::Relaxed);
            }
        });
        Some(Meter { child, level })
    }

    pub fn level(&self) -> f32 {
        self.level.load(std::sync::atomic::Ordering::Relaxed) as f32 / 32768.0
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Sounds = Sounds { microphone: true, computer: true };
    const NONE: Sounds = Sounds { microphone: false, computer: false };

    #[test]
    fn screen_without_sound_has_no_audio_options() {
        let a = arguments(Source::Screen, NONE, ":0", 1, None, "f.mp4").join(" ");
        assert!(a.contains("x11grab") && !a.contains("pulse") && !a.contains("aac") && a.contains("-crf 23"));
    }

    #[test]
    fn two_sounds_are_mixed() {
        let view = Path::new("/tmp/view");
        let a = arguments(Source::Camera, BOTH, ":0", 0, Some(view), "f.mp4").join(" ");
        assert!(a.contains("[1:a][2:a]amix") && a.contains("-map [sound]") && a.contains("-crf 28") && a.ends_with("/tmp/view"));
        assert!(!a.split(' ').any(|w| w == "-y"), "-y and -n together make ffmpeg refuse");
        let a = arguments(Source::Sound, BOTH, ":0", 2, None, "f.m4a").join(" ");
        assert!(a.contains("[0:a][1:a]amix") && !a.contains("libx264"));
    }
}
