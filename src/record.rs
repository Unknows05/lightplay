//! Screen, camera and sound recording. `ffmpeg` does the capturing; this starts
//! it, asks it to stop, and reports what happened.

use crate::settings::home;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

const CAMERA: &str = "/dev/video0";

#[derive(Clone, Copy, PartialEq, Debug)]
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

/// The ffmpeg arguments for one recording. `preview` is a local port that gets a
/// small live copy of the camera picture.
fn arguments(source: Source, sounds: Sounds, display: &str, preview: Option<u16>, file: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut add = |list: &[&str]| args.extend(list.iter().map(|s| s.to_string()));
    add(&["-hide_banner", "-loglevel", "error", "-nostats"]);
    let video = match source {
        Source::Screen => {
            add(&["-thread_queue_size", "1024", "-f", "x11grab", "-framerate", "30", "-i", display]);
            1
        }
        Source::Camera => {
            add(&["-thread_queue_size", "1024", "-f", "v4l2", "-input_format", "mjpeg", "-framerate", "30",
                "-video_size", "1280x720", "-ts", "abs", "-i", CAMERA]);
            1
        }
        Source::Sound => 0,
    };
    let mut audio = 0;
    for (wanted, device) in [(sounds.microphone, "default"), (sounds.computer, "@DEFAULT_MONITOR@")] {
        if wanted {
            add(&["-thread_queue_size", "1024", "-f", "pulse", "-name", "lightplay", "-i", device]);
            audio += 1;
        }
    }
    if audio == 2 {
        let mix = format!("[{}:a][{}:a]amix=inputs=2:normalize=0[sound]", video, video + 1);
        add(&["-filter_complex", &mix]);
    }
    if video == 1 {
        // H.264 needs an even width and height.
        add(&["-map", "0:v", "-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2", "-c:v", "libx264",
            "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p",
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
    if let Some(port) = preview {
        add(&["-map", "0:v", "-vf", "scale=640:-2", "-c:v", "mpeg1video", "-q:v", "5", "-bf", "0", "-an",
            "-f", "mpegts", &format!("udp://127.0.0.1:{port}?pkt_size=1316")]);
    }
    args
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

pub struct Recording {
    pub source: Source,
    pub file: PathBuf,
    pub preview: Option<u16>,
    child: Child,
    log: PathBuf,
    started: Instant,
    stopping: Option<Instant>,
}

impl Recording {
    pub fn start(source: Source, sounds: Sounds) -> Result<Self, String> {
        if !crate::platform::LINUX_EXTRAS {
            return Err("Recording is only available on Linux for now".into());
        }
        if source == Source::Sound && !sounds.microphone && !sounds.computer {
            return Err("Turn on the microphone or computer sound first".into());
        }
        let display = std::env::var("DISPLAY").unwrap_or_default();
        if source == Source::Screen && (display.is_empty() || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|w| !w.is_empty())) {
            return Err("Screen recording needs an X11 (Xorg) desktop session".into());
        }
        if source == Source::Camera && !Path::new(CAMERA).exists() {
            return Err("No camera found".into());
        }
        let file = new_file(source).map_err(|e| format!("Cannot create the recording folder: {e}"))?;
        let preview = (source == Source::Camera)
            .then(|| std::net::UdpSocket::bind("127.0.0.1:0").and_then(|s| s.local_addr()).ok())
            .flatten()
            .map(|a| a.port());
        let cache = home().join(".cache/lightplay");
        std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        let log = cache.join("record.log");
        let errors = File::create(&log).map_err(|e| e.to_string())?;
        let mut command = crate::platform::tool("ffmpeg");
        command
            .args(arguments(source, sounds, &display, preview, &file.to_string_lossy()))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(errors);
        // If the player dies, ffmpeg must not keep recording.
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
        let child = command.spawn().map_err(|e| format!("Cannot start ffmpeg: {e}"))?;
        Ok(Recording { source, file, preview, child, log, started: Instant::now(), stopping: None })
    }

    pub fn seconds(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// Ask ffmpeg to finish the file. `poll` reports when it has.
    pub fn stop(&mut self) {
        if self.stopping.is_none() {
            self.stopping = Some(Instant::now());
            if let Some(mut input) = self.child.stdin.take() {
                let _ = input.write_all(b"q");
            }
        }
    }

    /// `None` while still running, otherwise the saved file or the reason it failed.
    pub fn poll(&mut self) -> Option<Result<PathBuf, String>> {
        match self.child.try_wait() {
            Ok(None) => {
                if self.stopping.is_some_and(|t| t.elapsed() > Duration::from_secs(8)) {
                    let _ = self.child.kill();
                }
                None
            }
            Ok(Some(status)) => Some(self.result(status.success())),
            Err(e) => Some(Err(e.to_string())),
        }
    }

    fn result(&self, success: bool) -> Result<PathBuf, String> {
        let saved = std::fs::metadata(&self.file).is_ok_and(|m| m.len() > 0);
        if saved && (success || self.stopping.is_some()) {
            return Ok(self.file.clone());
        }
        let text = std::fs::read_to_string(&self.log).unwrap_or_default();
        let why = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ffmpeg stopped unexpectedly");
        Err(why.to_string())
    }

    /// Stop and wait, used when the player is closing.
    pub fn finish(mut self) {
        self.stop();
        while self.poll().is_none() {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Sounds = Sounds { microphone: true, computer: true };
    const NONE: Sounds = Sounds { microphone: false, computer: false };

    #[test]
    fn screen_without_sound_has_no_audio_options() {
        let a = arguments(Source::Screen, NONE, ":0", None, "f.mp4").join(" ");
        assert!(a.contains("x11grab") && !a.contains("pulse") && !a.contains("aac"));
    }

    #[test]
    fn two_sounds_are_mixed() {
        let a = arguments(Source::Camera, BOTH, ":0", Some(5000), "f.mp4").join(" ");
        assert!(a.contains("[1:a][2:a]amix") && a.contains("-map [sound]") && a.contains("udp://127.0.0.1:5000"));
        let a = arguments(Source::Sound, BOTH, ":0", None, "f.m4a").join(" ");
        assert!(a.contains("[0:a][1:a]amix") && !a.contains("libx264"));
    }
}
