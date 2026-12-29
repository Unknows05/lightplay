//! Every action the player has, with its default shortcut.
//! Menus, buttons and the keyboard all go through this one list.

use eframe::egui::{Key, Modifiers};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    QuickOpen, Open, OpenFolder, OpenUrl, Reopen, Close, SaveImage, SaveImageAuto, LoadSubtitle,
    Properties, Exit,
    PlayPause, Play, Pause, Stop, FrameStep, FrameBack, GoTo, RateUp, RateDown, RateReset,
    SeekForward, SeekBack, SeekForwardLarge, SeekBackLarge, KeyForward, KeyBack, Restart,
    Previous, Next, PreviousFile, NextFile, SetA, SetB, ClearAB,
    ToggleMenu, ToggleSeek, ToggleControls, ToggleInfo, ToggleStats, TogglePlaylist,
    PresetMinimal, PresetCompact, PresetNormal, Fullscreen, Zoom50, Zoom100, Zoom200, OnTop,
    VolumeUp, VolumeDown, Mute, AudioNext, AudioPrev, SubNext, SubPrev, SubToggle,
    AudioDelayUp, AudioDelayDown, SubDelayUp, SubDelayDown, AddFavorite, Options, Shortcuts, About,
    RecordScreen, RecordCamera, RecordSound, StopRecording, DarkMode, CardFootage, ShowInFolder,
}

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::CTRL;
const ALT: Modifiers = Modifiers::ALT;
const SHIFT: Modifiers = Modifiers::SHIFT;

pub struct Entry {
    pub cmd: Cmd,
    pub label: &'static str,
    pub key: Option<(Modifiers, Key)>,
}

macro_rules! table {
    ($($cmd:ident, $label:literal, $($m:ident $k:ident)?;)*) => {
        pub const TABLE: &[Entry] = &[$(Entry { cmd: Cmd::$cmd, label: $label, key: table!(@key $($m $k)?) },)*];
    };
    (@key) => { None };
    (@key $m:ident $k:ident) => { Some(($m, Key::$k)) };
}

table! {
    QuickOpen, "Quick Open File...", CTRL Q;
    Open, "Open File...", CTRL O;
    OpenFolder, "Open Folder...",;
    OpenUrl, "Open URL...",;
    Reopen, "Reopen File", CTRL E;
    Close, "Close", CTRL C;
    SaveImage, "Save Image As...", ALT I;
    SaveImageAuto, "Save Image", NONE F5;
    LoadSubtitle, "Load Subtitles...", CTRL L;
    Properties, "Properties", SHIFT F10;
    Exit, "Exit", ALT X;
    PlayPause, "Play / Pause", NONE Space;
    Play, "Play",;
    Pause, "Pause",;
    Stop, "Stop", NONE Period;
    FrameStep, "Frame Step", CTRL ArrowRight;
    FrameBack, "Frame Step Back", CTRL ArrowLeft;
    GoTo, "Go To...", CTRL G;
    RateUp, "Increase Rate", CTRL ArrowUp;
    RateDown, "Decrease Rate", CTRL ArrowDown;
    RateReset, "Reset Rate", CTRL R;
    SeekForward, "Jump Forward", NONE ArrowRight;
    SeekBack, "Jump Backward", NONE ArrowLeft;
    SeekForwardLarge, "Jump Forward (large)", ALT ArrowRight;
    SeekBackLarge, "Jump Backward (large)", ALT ArrowLeft;
    KeyForward, "Next Keyframe", SHIFT ArrowRight;
    KeyBack, "Previous Keyframe", SHIFT ArrowLeft;
    Restart, "Jump to Beginning", NONE Home;
    Previous, "Previous (chapter or file)", NONE PageUp;
    Next, "Next (chapter or file)", NONE PageDown;
    PreviousFile, "Previous File", CTRL PageUp;
    NextFile, "Next File", CTRL PageDown;
    SetA, "A-B Repeat: Set A", NONE OpenBracket;
    SetB, "A-B Repeat: Set B", NONE CloseBracket;
    ClearAB, "A-B Repeat: Clear", NONE Backslash;
    ToggleMenu, "Classic Menu Bar", CTRL Num0;
    ToggleSeek, "Timeline", CTRL Num1;
    ToggleControls, "Bottom Bar", CTRL Num2;
    ToggleInfo, "Information", CTRL Num3;
    ToggleStats, "Statistics", CTRL Num4;
    TogglePlaylist, "Playlist", CTRL Num7;
    PresetMinimal, "Minimal", NONE Num1;
    PresetCompact, "Compact", NONE Num2;
    PresetNormal, "Normal", NONE Num3;
    Fullscreen, "Full Screen", ALT Enter;
    Zoom50, "50%", ALT Num1;
    Zoom100, "100%", ALT Num2;
    Zoom200, "200%", ALT Num3;
    OnTop, "Always on Top", CTRL A;
    VolumeUp, "Volume Up", NONE ArrowUp;
    VolumeDown, "Volume Down", NONE ArrowDown;
    Mute, "Mute", CTRL M;
    AudioNext, "Next Audio Track", NONE A;
    AudioPrev, "Previous Audio Track", SHIFT A;
    SubNext, "Next Subtitle Track", NONE S;
    SubPrev, "Previous Subtitle Track", SHIFT S;
    SubToggle, "Show / Hide Subtitles", NONE W;
    AudioDelayUp, "Audio Delay +50 ms", NONE Plus;
    AudioDelayDown, "Audio Delay -50 ms", NONE Minus;
    SubDelayUp, "Subtitle Delay +50 ms", NONE F2;
    SubDelayDown, "Subtitle Delay -50 ms", NONE F1;
    AddFavorite, "Add to Favorites", SHIFT Q;
    Options, "Options...", NONE O;
    Shortcuts, "Keyboard Shortcuts",;
    About, "About",;
    RecordScreen, "Record Screen",;
    RecordCamera, "Record Camera",;
    RecordSound, "Record Sound",;
    StopRecording, "Stop Recording",;
    DarkMode, "Dark Mode",;
    CardFootage, "Card footage",;
    ShowInFolder, "Show in folder",;
}

pub fn entry(cmd: Cmd) -> &'static Entry {
    TABLE.iter().find(|e| e.cmd == cmd).expect("every command is listed")
}

pub fn shortcut_text(cmd: Cmd) -> String {
    let Some((m, key)) = entry(cmd).key else { return String::new() };
    let mut s = String::new();
    for (on, name) in [(m.ctrl, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
        if on {
            s.push_str(name);
        }
    }
    s + key.symbol_or_name()
}

/// Modifiers must match exactly, so that Ctrl+Left is not also a plain Left.
pub fn lookup(mods: Modifiers, key: Key) -> Option<Cmd> {
    let key = match key {
        Key::Equals => Key::Plus,
        k => k,
    };
    if key == Key::F11 {
        return Some(Cmd::Fullscreen);
    }
    TABLE.iter()
        .find(|e| e.key.is_some_and(|(m, k)| k == key && m.ctrl == mods.ctrl && m.alt == mods.alt && m.shift == mods.shift))
        .map(|e| e.cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_commands_share_a_shortcut() {
        for (i, a) in TABLE.iter().enumerate() {
            for b in &TABLE[i + 1..] {
                assert!(a.key.is_none() || a.key != b.key, "{:?} and {:?}", a.cmd, b.cmd);
                assert_ne!(a.cmd, b.cmd);
            }
        }
    }

    #[test]
    fn default_shortcuts() {
        assert_eq!(lookup(NONE, Key::Space), Some(Cmd::PlayPause));
        assert_eq!(lookup(NONE, Key::ArrowLeft), Some(Cmd::SeekBack));
        assert_eq!(lookup(CTRL, Key::ArrowLeft), Some(Cmd::FrameBack));
        assert_eq!(lookup(ALT, Key::Enter), Some(Cmd::Fullscreen));
        assert_eq!(shortcut_text(Cmd::Open), "Ctrl+O");
    }
}
