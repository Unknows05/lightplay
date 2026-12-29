//! Player state and what each command does.

use crate::awake::Awake;
use crate::card::{self, Card};
use crate::footage::Footage;
use crate::import::Summary;
use crate::home::Home;
use crate::commands::Cmd;
use crate::more::Menu;
use crate::theme;
use crate::mpv::{Mpv, PlayerEvent};
use crate::record::{self, Source};
use crate::recorder_page::RecordPage;
use crate::settings::{home, AfterPlay, Settings};
use crate::video::Video;
use eframe::egui::{self, ViewportCommand};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const MEDIA_EXT: &[&str] = &[
    "3g2", "3gp", "aac", "ac3", "aif", "aiff", "alac", "amr", "ape", "asf", "avi", "dat", "divx", "dts",
    "dv", "f4v", "flac", "flv", "m1v", "m2t", "m2ts", "m2v", "m4a", "m4b", "m4v", "mka", "mkv", "mov",
    "mp2", "mp3", "mp4", "mpc", "mpeg", "mpg", "mts", "mxf", "ogg", "ogm", "ogv", "opus", "rm", "rmvb",
    "ts", "vob", "wav", "webm", "wma", "wmv", "wv",
];
pub const SUB_EXT: &[&str] = &["srt", "ass", "ssa", "sub", "idx", "sup", "vtt", "smi"];
const PLAYLIST_EXT: &[&str] = &["m3u", "m3u8"];

pub fn has_ext(path: &str, list: &[&str]) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

pub fn file_name(path: &str) -> String {
    if path.contains("://") {
        return path.to_string();
    }
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

/// Sort "ep2" before "ep10".
fn natural_key(s: &str) -> Vec<(u64, String)> {
    let mut key: Vec<(u64, String)> = Vec::new();
    let mut digits = String::new();
    for ch in s.to_lowercase().chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else {
            if !digits.is_empty() {
                key.push((digits.parse().unwrap_or(u64::MAX), String::new()));
                digits.clear();
            }
            key.push((u64::MAX, ch.to_string()));
        }
    }
    if !digits.is_empty() {
        key.push((digits.parse().unwrap_or(u64::MAX), String::new()));
    }
    key
}

pub fn media_in_folder(dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.path().to_string_lossy().into_owned())
        .filter(|p| has_ext(p, MEDIA_EXT))
        .collect();
    files.sort_by_cached_key(|p| natural_key(p));
    files
}

fn read_m3u(path: &str) -> Vec<String> {
    let base = Path::new(path).parent().unwrap_or(Path::new("."));
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim_start_matches('\u{feff}').trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| if l.contains("://") { l.to_string() } else { base.join(l).to_string_lossy().into_owned() })
        .collect()
}

pub fn parse_time(text: &str) -> Option<f64> {
    let mut total = 0.0;
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    for part in parts {
        let n: f64 = part.parse().ok()?;
        if !n.is_finite() || n < 0.0 {
            return None;
        }
        total = total * 60.0 + n;
    }
    Some(total)
}

pub fn format_time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// Look for camera cards every few seconds, away from the screen's thread.
fn watch_cards(ctx: egui::Context) -> Receiver<Vec<Card>> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let mut last = Vec::new();
        loop {
            let now = card::cards();
            if now != last {
                if send.send(now.clone()).is_err() {
                    break;
                }
                last = now;
                ctx.request_repaint();
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
    receive
}

fn count(root: PathBuf, send: Sender<(PathBuf, Summary)>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let found = crate::import::summary(&root);
        let _ = send.send((root, found));
        ctx.request_repaint();
    });
}

#[derive(Clone)]
pub struct Track {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub selected: bool,
}

/// What the player looks like right now, read from mpv once per frame.
#[derive(Default)]
pub struct Status {
    pub loaded: bool,
    pub paused: bool,
    pub time: f64,
    pub duration: f64,
    pub speed: f64,
    pub tracks: Vec<Track>,
    pub chapters: Vec<(f64, String)>,
    pub subtitles_shown: bool,
}

pub enum Picked {
    Files(Vec<PathBuf>),
    Add(Vec<PathBuf>),
    Folder(PathBuf),
    Subtitle(PathBuf),
    Image(PathBuf),
    SavePlaylist(PathBuf),
    Nothing,
}

#[derive(PartialEq)]
pub enum Dialog {
    None,
    Url,
    GoTo,
    Properties,
    Options,
    Shortcuts,
    About,
}

type Counts = (Sender<(PathBuf, Summary)>, Receiver<(PathBuf, Summary)>);

pub struct App {
    pub mpv: Arc<Mpv>,
    pub video: Video,
    pub settings: Settings,
    pub status: Status,
    pub playlist: Vec<String>,
    pub current: usize,
    pub dialog: Dialog,
    pub input: String,
    pub fullscreen: bool,
    /// size of everything around the video, used by the zoom commands
    pub chrome: egui::Vec2,
    message: Option<(String, Instant)>,
    picks: (Sender<Picked>, Receiver<Picked>),
    picking: bool,
    ended: bool,
    awake: Awake,
    pub menu: Menu,
    pub footage: Option<Footage>,
    /// a clip from the card is playing; the footage page waits behind it
    pub footage_hidden: bool,
    pub home: Home,
    /// Home was asked for while a video is still loaded
    pub at_home: bool,
    pub cards: Vec<Card>,
    card_news: Receiver<Vec<Card>>,
    /// what is on each card, counted in the background
    pub card_info: std::collections::HashMap<PathBuf, Summary>,
    counted: Counts,
    /// the click that closed the More menu must not also pause the video
    pub swallow_click: bool,
    pub more_button: egui::Rect,
    /// what is being recorded right now, by whichever process
    pub recording: Option<record::Active>,
    pub record_page: Option<RecordPage>,
    /// when the newest result we have told about was written
    record_seen: Option<std::time::SystemTime>,
    record_checked: Instant,
    /// when the mouse last moved, for hiding it in full screen
    pub mouse_moved: Instant,
    last_save: Instant,
    title: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, files: Vec<String>, show_card: bool) -> Result<Self, String> {
        let mut settings = Settings::load();
        // no need to ask when the desktop already uses LightPlay
        if !settings.asked_default && crate::system::is_default_player() {
            settings.asked_default = true;
            settings.save();
        }
        let volume = settings.volume.to_string();
        let sub_scale = settings.sub_scale.to_string();
        let automatic = if cfg!(target_os = "linux") { "vaapi-copy,auto-copy-safe" } else { "auto-copy-safe" };
        let hwdec = if settings.hardware_decoding { automatic } else { "no" };
        // LIGHTPLAY_AO lets the test scripts run silently.
        let ao = std::env::var("LIGHTPLAY_AO").unwrap_or_default();
        let mut options = vec![
            ("config", "no"),
            ("vo", "libmpv"),
            ("terminal", "no"),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("input-default-bindings", "no"),
            ("audio-client-name", "lightplay"),
            ("sub-auto", "fuzzy"),
            // show subtitles even when no track is marked as default
            ("subs-fallback", "yes"),
            ("ytdl", "no"),
            ("osd-level", "1"),
            ("hwdec", hwdec),
            ("volume", volume.as_str()),
            ("volume-max", "100"),
            ("mute", if settings.mute { "yes" } else { "no" }),
            ("sub-scale", sub_scale.as_str()),
            ("screenshot-dir", settings.screenshot_dir.as_str()),
            // the same, under the name older versions know
            ("screenshot-directory", settings.screenshot_dir.as_str()),
            ("screenshot-template", "lightplay-%F-%wH.%wM.%wS-%03n"),
        ];
        if !ao.is_empty() {
            options.push(("ao", ao.as_str()));
        }
        // On laptops with two graphics chips, decode on the Intel one: it saves power.
        let intel = intel_render_node();
        if let Some(node) = &intel {
            options.push(("vaapi-device", node.as_str()));
        }
        // Extra mpv options for troubleshooting, e.g. LIGHTPLAY_MPV_OPTS="fbo-format=rgba8".
        let extra = std::env::var("LIGHTPLAY_MPV_OPTS").unwrap_or_default();
        options.extend(extra.split(',').filter_map(|kv| kv.split_once('=')));
        let mpv = Arc::new(Mpv::new(&options)?);
        let loader = cc.get_proc_address.ok_or("no OpenGL")?;
        let ctx = cc.egui_ctx.clone();
        mpv.init_gl(loader, Box::new(move || ctx.request_repaint()))?;
        theme::load_font(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, settings.dark);
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let mut app = App {
            mpv,
            video: Video::default(),
            status: Status::default(),
            playlist: Vec::new(),
            current: 0,
            dialog: Dialog::None,
            input: String::new(),
            fullscreen: false,
            chrome: egui::vec2(0.0, 90.0),
            message: None,
            picks: channel(),
            picking: false,
            ended: false,
            awake: Awake::default(),
            menu: Menu::default(),
            footage: None,
            footage_hidden: false,
            home: Home::default(),
            at_home: false,
            cards: if show_card { card::cards() } else { Vec::new() },
            card_news: watch_cards(cc.egui_ctx.clone()),
            card_info: Default::default(),
            counted: channel(),
            swallow_click: false,
            more_button: egui::Rect::NOTHING,
            recording: None,
            record_page: None,
            record_seen: record::last_done().map(|d| d.0),
            record_checked: Instant::now(),
            mouse_moved: Instant::now(),
            last_save: Instant::now(),
            title: String::new(),
            settings,
        };
        for card in &app.cards {
            count(card.root.clone(), app.counted.0.clone(), cc.egui_ctx.clone());
        }
        if show_card {
            app.show_footage(&cc.egui_ctx);
        }
        if app.settings.on_top {
            cc.egui_ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }
        app.open(files);
        Ok(app)
    }

    pub fn say(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.message = Some((text, Instant::now()));
    }

    pub fn message(&self) -> Option<&str> {
        self.message.as_ref().filter(|m| m.1.elapsed() < Duration::from_secs(4)).map(|m| m.0.as_str())
    }

    pub fn current_file(&self) -> Option<&str> {
        self.playlist.get(self.current).map(String::as_str)
    }

    /// Replace the playlist with these files, folders or URLs and start playing.
    pub fn open(&mut self, items: Vec<String>) {
        let list = expand(items);
        if list.is_empty() {
            return;
        }
        self.remember();
        self.playlist = list;
        self.play_index(0);
    }

    pub fn add(&mut self, items: Vec<String>) {
        let was_empty = self.playlist.is_empty();
        self.playlist.extend(expand(items));
        if was_empty && !self.playlist.is_empty() {
            self.play_index(0);
        }
    }

    pub fn play_index(&mut self, index: usize) {
        let Some(file) = self.playlist.get(index).cloned() else { return };
        self.remember();
        self.current = index;
        self.at_home = false;
        self.record_page = None;
        self.ended = false;
        self.status = Status::default();
        let start = self.settings.position(&file).filter(|_| self.settings.remember_position);
        let option = match start {
            Some(at) => format!("start={at:.2}"),
            None => "start=none".to_string(),
        };
        self.mpv.command(&["loadfile", &file, "replace", &option]);
        self.mpv.set("pause", "no");
        self.settings.add_recent(&file);
        self.settings.save();
    }

    /// Store where we are in the current file, for resuming later.
    fn remember(&mut self) {
        if !self.status.loaded {
            return;
        }
        if let Some(file) = self.playlist.get(self.current) {
            let at = if self.ended { self.status.duration } else { self.status.time };
            self.settings.store_position(file, at, self.status.duration);
        }
    }

    pub fn close_file(&mut self) {
        self.remember();
        self.mpv.command(&["stop"]);
        self.status = Status::default();
        self.playlist.clear();
        self.current = 0;
        self.settings.save();
    }

    pub fn remove_from_playlist(&mut self, index: usize) {
        if index >= self.playlist.len() {
            return;
        }
        if index == self.current {
            self.remember();
            self.mpv.command(&["stop"]);
            self.status = Status::default();
        }
        self.playlist.remove(index);
        if index < self.current || self.current >= self.playlist.len() {
            self.current = self.current.saturating_sub(1);
        }
    }

    fn step_file(&mut self, by: isize) {
        if self.playlist.len() > 1 {
            let next = self.current as isize + by;
            if next >= 0 && (next as usize) < self.playlist.len() {
                self.play_index(next as usize);
            }
            return;
        }
        // A single file: move through the other media files next to it.
        let Some(file) = self.current_file().map(str::to_string) else { return };
        let Some(dir) = Path::new(&file).parent() else { return };
        let files = media_in_folder(dir);
        let Some(here) = files.iter().position(|f| *f == file) else { return };
        let next = here as isize + by;
        match usize::try_from(next).ok().and_then(|n| files.get(n)) {
            Some(f) => self.open(vec![f.clone()]),
            None => self.say("No more files in this folder"),
        }
    }

    fn step_chapter(&mut self, by: isize) {
        let chapter = self.mpv.number("chapter").unwrap_or(-1.0) as isize;
        let count = self.status.chapters.len() as isize;
        if count > 1 && chapter + by >= 0 && chapter + by < count {
            self.mpv.command(&["add", "chapter", &by.to_string()]);
        } else {
            self.step_file(by);
        }
    }

    pub fn seek_to(&mut self, seconds: f64, exact: bool) {
        if self.status.loaded {
            self.ended = false;
            let mode = if exact { "absolute+exact" } else { "absolute+keyframes" };
            self.mpv.command(&["seek", &format!("{seconds:.3}"), mode]);
        }
    }

    fn seek_by(&mut self, seconds: f64, mode: &str) {
        if self.status.loaded {
            self.ended = false;
            self.mpv.command(&["seek", &seconds.to_string(), mode]);
        }
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.settings.volume = volume.clamp(0.0, 100.0);
        self.mpv.set("volume", self.settings.volume);
    }

    pub fn set_speed(&mut self, speed: f64) {
        let speed = speed.clamp(0.125, 8.0);
        self.mpv.set("speed", speed);
        self.say(format!("Speed: {speed}x"));
    }

    fn add_delay(&mut self, property: &str, name: &str, by: f64) {
        let value = self.mpv.number(property).unwrap_or(0.0) + by;
        self.mpv.set(property, format!("{value:.3}"));
        self.say(format!("{name} delay: {:.0} ms", value * 1000.0));
    }

    fn cycle_track(&mut self, property: &str, direction: &str) {
        self.mpv.command(&["cycle", property, direction]);
        let pattern = if property == "audio" { "Audio: ${aid} ${current-tracks/audio/lang}" } else { "Subtitles: ${sid} ${current-tracks/sub/lang}" };
        self.mpv.command(&["expand-properties", "show-text", pattern]);
    }

    fn pick(&mut self, ctx: &egui::Context, job: impl FnOnce(rfd::FileDialog) -> Picked + Send + 'static) {
        if self.picking {
            return;
        }
        self.picking = true;
        let tx = self.picks.0.clone();
        let ctx = ctx.clone();
        let folder = self
            .current_file()
            .or(self.settings.recent.first().map(String::as_str))
            .and_then(|f| Path::new(f).parent())
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| home().join("Videos"));
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new().set_directory(folder);
            let _ = tx.send(job(dialog));
            ctx.request_repaint();
        });
    }

    pub fn pick_files(&mut self, ctx: &egui::Context, add: bool) {
        self.pick(ctx, move |d| {
            let all: Vec<&str> = MEDIA_EXT.iter().chain(PLAYLIST_EXT).copied().collect();
            match d.add_filter("Media files", &all).add_filter("All files", &["*"]).pick_files() {
                Some(f) if add => Picked::Add(f),
                Some(f) => Picked::Files(f),
                None => Picked::Nothing,
            }
        });
    }

    pub fn save_playlist(&mut self, ctx: &egui::Context) {
        self.pick(ctx, |d| {
            d.set_file_name("playlist.m3u8").save_file().map_or(Picked::Nothing, Picked::SavePlaylist)
        });
    }

    fn poll_picker(&mut self) {
        while let Ok(picked) = self.picks.1.try_recv() {
            self.picking = false;
            let text = |v: Vec<PathBuf>| v.into_iter().map(|p| p.to_string_lossy().into_owned()).collect();
            match picked {
                Picked::Files(f) => self.open(text(f)),
                Picked::Add(f) => self.add(text(f)),
                Picked::Folder(f) => self.open(text(vec![f])),
                Picked::Subtitle(f) => self.load_subtitle(&f.to_string_lossy()),
                Picked::Image(f) => self.mpv.command(&["screenshot-to-file", &f.to_string_lossy()]),
                Picked::SavePlaylist(f) => match std::fs::write(&f, format!("#EXTM3U\n{}\n", self.playlist.join("\n"))) {
                    Ok(()) => self.say("Playlist saved"),
                    Err(e) => self.say(format!("Could not save playlist: {e}")),
                },
                Picked::Nothing => {}
            }
        }
    }

    pub fn load_subtitle(&mut self, path: &str) {
        if self.status.loaded {
            self.mpv.command(&["sub-add", path, "select"]);
            self.say(format!("Subtitles: {}", file_name(path)));
        } else {
            self.say("Open a video before loading subtitles");
        }
    }

    pub fn run(&mut self, ctx: &egui::Context, cmd: Cmd) {
        // playing again means going back to the video
        if matches!(cmd, Cmd::PlayPause | Cmd::Play) {
            self.at_home = false;
        }
        use Cmd::*;
        match cmd {
            QuickOpen | Open => self.pick_files(ctx, false),
            OpenFolder => self.pick(ctx, |d| d.pick_folder().map_or(Picked::Nothing, Picked::Folder)),
            OpenUrl => {
                self.input.clear();
                self.dialog = Dialog::Url;
            }
            Reopen => self.play_index(self.current),
            Close => self.close_file(),
            SaveImage => {
                if self.status.loaded {
                    self.pick(ctx, |d| {
                        d.set_file_name("frame.png")
                            .add_filter("Image", &["png", "jpg", "webp"])
                            .save_file()
                            .map_or(Picked::Nothing, Picked::Image)
                    });
                }
            }
            SaveImageAuto => {
                if self.status.loaded {
                    let _ = std::fs::create_dir_all(&self.settings.screenshot_dir);
                    self.mpv.command(&["screenshot"]);
                    let dir = self.settings.screenshot_dir.clone();
                    self.say(format!("Image saved to {dir}"));
                }
            }
            LoadSubtitle => self.pick(ctx, |d| {
                d.add_filter("Subtitles", SUB_EXT).pick_file().map_or(Picked::Nothing, Picked::Subtitle)
            }),
            Properties => self.dialog = Dialog::Properties,
            Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
            PlayPause | Play => {
                if !self.status.loaded {
                    self.play_index(self.current);
                } else if self.ended {
                    self.seek_to(0.0, true);
                    self.mpv.set("pause", "no");
                } else if cmd == Play {
                    self.mpv.set("pause", "no");
                } else {
                    self.mpv.command(&["cycle", "pause"]);
                }
            }
            Pause => self.mpv.set("pause", "yes"),
            Stop => {
                self.remember();
                self.settings.positions.retain(|p| Some(p.0.as_str()) != self.playlist.get(self.current).map(String::as_str));
                self.mpv.command(&["stop"]);
                self.status = Status::default();
            }
            FrameStep => self.mpv.command(&["frame-step"]),
            FrameBack => self.mpv.command(&["frame-back-step"]),
            GoTo => {
                self.input = format_time(self.status.time);
                self.dialog = Dialog::GoTo;
            }
            RateUp => self.set_speed(self.status.speed.max(0.125) * 2f64.powf(0.25)),
            RateDown => self.set_speed(self.status.speed.max(0.125) / 2f64.powf(0.25)),
            RateReset => self.set_speed(1.0),
            SeekForward => self.seek_by(self.settings.seek_step, "relative+exact"),
            SeekBack => self.seek_by(-self.settings.seek_step, "relative+exact"),
            SeekForwardLarge => self.seek_by(self.settings.seek_step * 4.0, "relative+exact"),
            SeekBackLarge => self.seek_by(-self.settings.seek_step * 4.0, "relative+exact"),
            KeyForward => self.seek_by(1.0, "relative+keyframes"),
            KeyBack => self.seek_by(-1.0, "relative+keyframes"),
            Restart => self.seek_to(0.0, true),
            Previous => self.step_chapter(-1),
            Next => self.step_chapter(1),
            PreviousFile => self.step_file(-1),
            NextFile => self.step_file(1),
            SetA => {
                self.mpv.set("ab-loop-a", format!("{:.3}", self.status.time));
                self.say(format!("Repeat from {}", format_time(self.status.time)));
            }
            SetB => {
                self.mpv.set("ab-loop-b", format!("{:.3}", self.status.time));
                self.say(format!("Repeat until {}", format_time(self.status.time)));
            }
            ClearAB => {
                self.mpv.set("ab-loop-a", "no");
                self.mpv.set("ab-loop-b", "no");
                self.say("A-B repeat cleared");
            }
            ToggleMenu => self.settings.classic_menu ^= true,
            ToggleSeek => self.settings.show_timeline ^= true,
            ToggleControls => self.settings.show_bar ^= true,
            DarkMode => {
                self.settings.dark ^= true;
                theme::apply(ctx, self.settings.dark);
                self.settings.save();
            }
            ToggleInfo => self.settings.information ^= true,
            ToggleStats => self.settings.statistics ^= true,
            TogglePlaylist => self.settings.playlist ^= true,
            PresetMinimal | PresetCompact | PresetNormal => {
                let s = &mut self.settings;
                s.show_bar = cmd != PresetMinimal;
                s.show_timeline = cmd == PresetNormal;
                s.information = false;
                s.statistics = false;
            }
            Fullscreen => ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!self.fullscreen)),
            Zoom50 => self.zoom(ctx, 0.5),
            Zoom100 => self.zoom(ctx, 1.0),
            Zoom200 => self.zoom(ctx, 2.0),
            OnTop => {
                self.settings.on_top ^= true;
                let level = if self.settings.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
            }
            VolumeUp | VolumeDown => {
                let step = if cmd == VolumeUp { self.settings.volume_step } else { -self.settings.volume_step };
                self.set_volume(self.settings.volume + step);
                self.say(format!("Volume: {:.0}%", self.settings.volume));
            }
            Mute => {
                self.settings.mute ^= true;
                self.mpv.set("mute", if self.settings.mute { "yes" } else { "no" });
                self.say(if self.settings.mute { "Muted" } else { "Sound on" });
            }
            AudioNext => self.cycle_track("audio", "up"),
            AudioPrev => self.cycle_track("audio", "down"),
            SubNext => self.cycle_track("sub", "up"),
            SubPrev => self.cycle_track("sub", "down"),
            SubToggle => self.mpv.command(&["cycle", "sub-visibility"]),
            AudioDelayUp => self.add_delay("audio-delay", "Audio", 0.05),
            AudioDelayDown => self.add_delay("audio-delay", "Audio", -0.05),
            SubDelayUp => self.add_delay("sub-delay", "Subtitle", 0.05),
            SubDelayDown => self.add_delay("sub-delay", "Subtitle", -0.05),
            AddFavorite => {
                if let Some(file) = self.current_file().map(str::to_string) {
                    if !self.settings.favorites.contains(&file) {
                        self.settings.favorites.push(file);
                        self.settings.save();
                    }
                    self.say("Added to favorites");
                }
            }
            Options => self.dialog = Dialog::Options,
            Shortcuts => self.dialog = Dialog::Shortcuts,
            About => self.dialog = Dialog::About,
            CardFootage => self.show_footage(ctx),
            ShowInFolder => {
                if let Some(file) = self.current_file() {
                    crate::platform::show_in_folder(Path::new(file));
                }
            }
            RecordScreen => self.show_recorder(Source::Screen, ctx),
            RecordCamera => self.show_recorder(Source::Camera, ctx),
            RecordSound => self.show_recorder(Source::Sound, ctx),
            StopRecording => record::stop(),
        }
    }

    /// True while the window shows the live camera picture.
    pub fn show_recorder(&mut self, tab: Source, ctx: &egui::Context) {
        if !crate::platform::LINUX_EXTRAS {
            self.say("Recording is only available on Linux for now");
            return;
        }
        if self.status.loaded && !self.status.paused {
            self.run(ctx, Cmd::Pause);
        }
        if self.fullscreen {
            self.run(ctx, Cmd::Fullscreen);
        }
        match &self.footage {
            Some(f) if !f.busy() => self.footage = None,
            Some(_) => self.footage_hidden = true,
            None => {}
        }
        self.record_page = Some(RecordPage::new(tab, ctx));
    }

    /// Follow recordings, whoever started them.
    fn poll_recording(&mut self) {
        if self.record_checked.elapsed() < Duration::from_millis(400) {
            return;
        }
        self.record_checked = Instant::now();
        self.recording = record::active();
        let Some((when, done)) = record::last_done() else { return };
        if self.record_seen == Some(when) {
            return;
        }
        self.record_seen = Some(when);
        match done.file {
            Some(file) => {
                let file = file.to_string_lossy().into_owned();
                self.settings.add_recent(&file);
                self.settings.save();
                let short = file.replacen(&*home().to_string_lossy(), "~", 1);
                self.say(format!("Saved: {short}"));
            }
            None => self.say(format!("Recording failed: {}", done.problem)),
        }
    }

    fn zoom(&mut self, ctx: &egui::Context, factor: f32) {
        let (Some(w), Some(h)) = (self.mpv.number("dwidth"), self.mpv.number("dheight")) else { return };
        let scale = factor / ctx.pixels_per_point();
        let size = egui::vec2(w as f32 * scale, h as f32 * scale) + self.chrome;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
    }

    fn read_tracks(&self) -> Vec<Track> {
        let count = self.mpv.number("track-list/count").unwrap_or(0.0) as usize;
        (0..count)
            .filter_map(|i| {
                let get = |name: &str| self.mpv.get(&format!("track-list/{i}/{name}"));
                let id = get("id")?;
                let mut label = format!("Track {id}");
                for extra in ["lang", "title", "codec"] {
                    if let Some(v) = get(extra) {
                        label = format!("{label} - {v}");
                    }
                }
                Some(Track { id, kind: get("type")?, label, selected: get("selected").as_deref() == Some("yes") })
            })
            .collect()
    }

    fn read_chapters(&self) -> Vec<(f64, String)> {
        let count = self.mpv.number("chapter-list/count").unwrap_or(0.0) as usize;
        (0..count)
            .filter_map(|i| {
                let time = self.mpv.number(&format!("chapter-list/{i}/time"))?;
                let title = self.mpv.get(&format!("chapter-list/{i}/title")).unwrap_or_else(|| format!("Chapter {}", i + 1));
                Some((time, title))
            })
            .collect()
    }

    /// Called once per frame: take in mpv events and refresh what we show.
    /// Is the Home page what should be on screen?
    pub fn on_home(&self) -> bool {
        (self.at_home || self.current_file().is_none())
            && (self.footage.is_none() || self.footage_hidden)
            && self.record_page.is_none()
    }

    pub fn go_home(&mut self, ctx: &egui::Context) {
        if self.status.loaded && !self.status.paused {
            self.run(ctx, Cmd::Pause);
        }
        if self.fullscreen {
            self.run(ctx, Cmd::Fullscreen);
        }
        match &self.footage {
            Some(f) if !f.busy() => self.footage = None,
            Some(_) => self.footage_hidden = true,
            None => {}
        }
        self.record_page = None;
        self.at_home = true;
    }

    pub fn show_footage(&mut self, ctx: &egui::Context) {
        self.footage_hidden = false;
        self.record_page = None;
        // nothing should keep playing behind the page
        if (self.footage.is_some() || !self.cards.is_empty()) && self.status.loaded && !self.status.paused {
            self.run(ctx, Cmd::Pause);
        }
        if self.footage.is_some() {
            return;
        }
        match self.cards.first() {
            Some(card) => {
                self.footage = Some(Footage::new(card.clone(), ctx));
            }
            None => self.say("No camera card found. Plug one in, then try again."),
        }
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        while let Ok((root, found)) = self.counted.1.try_recv() {
            self.card_info.insert(root, found);
        }
        while let Ok(cards) = self.card_news.try_recv() {
            if let Some(card) = cards.iter().find(|c| !self.cards.contains(c)) {
                self.say(format!("Card found: {}", card.name));
            }
            if let Some(f) = &mut self.footage {
                f.gone |= !cards.contains(&f.card);
            }
            self.cards = cards;
            self.card_info.retain(|root, _| self.cards.iter().any(|c| &c.root == root));
            for card in &self.cards {
                count(card.root.clone(), self.counted.0.clone(), ctx.clone());
            }
        }
        // a page for a card that was pulled out is closed, once nothing is showing on it
        if let Some(f) = &mut self.footage {
            f.gone |= !f.card.root.exists() || (!self.cards.is_empty() && !self.cards.contains(&f.card));
            if f.gone && !f.busy() {
                self.footage = None;
                self.say("The card was removed");
            }
        }
        self.poll_picker();
        self.poll_recording();
        for event in self.mpv.events() {
            match event {
                PlayerEvent::FileLoaded => {
                    self.status.loaded = true;
                    self.ended = false;
                    self.status.chapters = self.read_chapters();
                }
                PlayerEvent::Failed(why) => {
                    let name = self.current_file().map(file_name).unwrap_or_default();
                    self.status = Status::default();
                    self.say(format!("Cannot play {name}: {why}"));
                }
            }
        }
        if self.status.loaded {
            self.status.paused = self.mpv.flag("pause");
            self.status.time = self.mpv.number("time-pos").unwrap_or(self.status.time);
            self.status.duration = self.mpv.number("duration").unwrap_or(self.status.duration);
            self.status.speed = self.mpv.number("speed").unwrap_or(1.0);
            self.status.subtitles_shown = self.mpv.flag("sub-visibility");
            self.status.tracks = self.read_tracks();
            let eof = self.mpv.flag("eof-reached");
            if eof && !self.ended {
                self.ended = true;
                self.finished(ctx);
            } else if !eof {
                self.ended = false;
            }
        }
        // Only a moving picture keeps the screen on; paused, stopped or music does not.
        let video = self.status.tracks.iter().any(|t| t.kind == "video" && t.selected);
        let watching = self.status.loaded && !self.status.paused && !self.ended && video;
        self.awake.set(watching);
        if self.last_save.elapsed() > Duration::from_secs(10) {
            self.last_save = Instant::now();
            self.remember();
            self.settings.save();
        }
        let title = match self.current_file() {
            Some(f) => format!("{} - LightPlay", file_name(f)),
            None => "LightPlay".to_string(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn finished(&mut self, ctx: &egui::Context) {
        self.remember();
        let more = self.current + 1 < self.playlist.len();
        match self.settings.after_play {
            AfterPlay::RepeatFile => {
                self.seek_to(0.0, true);
                self.mpv.set("pause", "no");
            }
            _ if more => self.play_index(self.current + 1),
            AfterPlay::RepeatPlaylist => self.play_index(0),
            AfterPlay::NextInFolder => self.step_file(1),
            AfterPlay::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
            AfterPlay::Nothing => {}
        }
    }

    pub fn shutdown(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(f) = &mut self.footage {
            f.stop_and_wait();
        }
        self.awake.set(false);
        // with no icon and no key there would be no way left to stop it
        if record::active().is_some() && !self.settings.record_icon && self.settings.record_hotkey.is_empty() {
            record::stop();
        }
        self.remember();
        self.settings.save();
        self.mpv.free_gl();
        if let Some(gl) = gl {
            self.video.destroy(gl);
        }
    }
}

fn intel_render_node() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    std::fs::read_dir("/sys/class/drm").ok()?.flatten().find_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        let vendor = std::fs::read_to_string(entry.path().join("device/vendor")).ok()?;
        (name.starts_with("renderD") && vendor.trim() == "0x8086").then(|| format!("/dev/dri/{name}"))
    })
}

/// Folders become their media files and .m3u files become their entries.
fn expand(items: Vec<String>) -> Vec<String> {
    let mut list = Vec::new();
    for item in items {
        if Path::new(&item).is_dir() {
            list.extend(media_in_folder(Path::new(&item)));
        } else if has_ext(&item, PLAYLIST_EXT) && Path::new(&item).is_file() {
            list.extend(read_m3u(&item));
        } else {
            list.push(item);
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(parse_time("90"), Some(90.0));
        assert_eq!(parse_time("1:02:03"), Some(3723.0));
        assert_eq!(parse_time("x"), None);
        assert_eq!(parse_time("-1"), None);
        assert_eq!(format_time(3723.4), "1:02:03");
        assert_eq!(format_time(65.0), "01:05");
    }

    #[test]
    fn numbers_sort_naturally() {
        let mut v = vec!["ep10.mkv", "ep2.mkv", "Ep1.mkv"];
        v.sort_by_cached_key(|s| natural_key(s));
        assert_eq!(v, ["Ep1.mkv", "ep2.mkv", "ep10.mkv"]);
    }
}
