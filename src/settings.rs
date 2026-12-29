//! Saved settings, in ~/.config/lightplay/settings.json.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
pub enum AfterPlay {
    Nothing,
    NextInFolder,
    RepeatFile,
    RepeatPlaylist,
    Exit,
}

impl AfterPlay {
    pub const ALL: [(AfterPlay, &'static str); 5] = [
        (AfterPlay::Nothing, "Do nothing"),
        (AfterPlay::NextInFolder, "Play next file in folder"),
        (AfterPlay::RepeatFile, "Repeat file"),
        (AfterPlay::RepeatPlaylist, "Repeat playlist"),
        (AfterPlay::Exit, "Exit"),
    ];
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub volume: f64,
    pub mute: bool,
    pub dark: bool,
    /// folders on the Home page, in no particular order
    pub home_folders: Vec<String>,
    pub show_recent: bool,
    pub footage_folder: String,
    pub footage_camera: String,
    pub card_watch: bool,
    pub asked_default: bool,
    /// asked to add the single-file package to the applications
    pub asked_install: bool,
    pub classic_menu: bool,
    pub show_timeline: bool,
    pub show_bar: bool,
    pub information: bool,
    pub statistics: bool,
    pub playlist: bool,
    pub on_top: bool,
    pub after_play: AfterPlay,
    pub remember_position: bool,
    pub hardware_decoding: bool,
    pub seek_step: f64,
    pub volume_step: f64,
    pub sub_scale: f64,
    pub screenshot_dir: String,
    pub record_microphone: bool,
    pub record_computer: bool,
    /// 0 small, 1 good, 2 best
    pub record_quality: u8,
    /// a record button near the clock
    pub record_icon: bool,
    /// keys that start and stop a screen recording anywhere, or empty
    pub record_hotkey: String,
    pub recent: Vec<String>,
    pub favorites: Vec<String>,
    /// (file, seconds), newest first
    pub positions: Vec<(String, f64)>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            volume: 100.0,
            mute: false,
            dark: false,
            home_folders: vec!["open".into()],
            show_recent: true,
            footage_folder: String::new(),
            footage_camera: String::new(),
            card_watch: true,
            asked_default: false,
            asked_install: false,
            classic_menu: false,
            show_timeline: true,
            show_bar: true,
            information: false,
            statistics: false,
            playlist: false,
            on_top: false,
            after_play: AfterPlay::Nothing,
            remember_position: true,
            hardware_decoding: true,
            seek_step: 5.0,
            volume_step: 5.0,
            sub_scale: 1.0,
            screenshot_dir: home().join("Pictures").to_string_lossy().into_owned(),
            record_microphone: true,
            record_computer: false,
            record_quality: 1,
            record_icon: true,
            record_hotkey: String::new(),
            recent: Vec::new(),
            favorites: Vec::new(),
            positions: Vec::new(),
        }
    }
}

pub use crate::platform::home;

fn path() -> PathBuf {
    crate::platform::config_dir().join("lightplay/settings.json")
}

impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = path();
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(path.parent().unwrap())?;
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
            std::fs::rename(&tmp, &path)
        };
        if let Err(e) = write() {
            eprintln!("lightplay: could not save settings: {e}");
        }
    }

    /// Take one file out of the recent list, with the place it was stopped at.
    pub fn forget_recent(&mut self, file: &str) {
        self.recent.retain(|f| f != file);
        self.positions.retain(|(f, _)| f != file);
    }

    pub fn add_recent(&mut self, file: &str) {
        self.recent.retain(|f| f != file);
        self.recent.insert(0, file.to_string());
        self.recent.truncate(20);
    }

    pub fn position(&self, file: &str) -> Option<f64> {
        self.positions.iter().find(|p| p.0 == file).map(|p| p.1)
    }

    /// Keep the position only when it is worth resuming: not at the very start or end.
    pub fn store_position(&mut self, file: &str, at: f64, duration: f64) {
        self.positions.retain(|p| p.0 != file);
        if self.remember_position && at > 5.0 && at < duration - 5.0 {
            self.positions.insert(0, (file.to_string(), at));
            self.positions.truncate(200);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_ignore_start_and_end() {
        let mut s = Settings::default();
        s.store_position("a", 2.0, 100.0);
        s.store_position("b", 98.0, 100.0);
        assert!(s.positions.is_empty());
        s.store_position("a", 40.0, 100.0);
        assert_eq!(s.position("a"), Some(40.0));
        s.store_position("a", 99.0, 100.0);
        assert_eq!(s.position("a"), None);
    }

    #[test]
    fn recent_is_unique_and_newest_first() {
        let mut s = Settings::default();
        for f in ["a", "b", "a"] {
            s.add_recent(f);
        }
        assert_eq!(s.recent, ["a", "b"]);
    }
}
