//! The "More" menu: a few everyday rows first, everything else one step further.

use crate::app::{file_name, format_time, App};
use crate::commands::{entry, shortcut_text, Cmd};
use crate::settings::AfterPlay;
use crate::theme::{palette, Palette};
use crate::widgets::{icon, Icon};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Main, Speed, Audio, Subtitles, Picture, Record, All, File, Recent, Jump, Chapters, Repeat, View, End, Favorites, Volume,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Main => "",
            Page::Speed => "Playback speed",
            Page::Audio => "Sound and language",
            Page::Subtitles => "Subtitles",
            Page::Picture => "Picture",
            Page::Record => "Record",
            Page::All => "All options",
            Page::File => "File",
            Page::Recent => "Recent files",
            Page::Jump => "Jump and chapters",
            Page::Chapters => "Chapters",
            Page::Repeat => "Repeat a part, frame by frame",
            Page::View => "What is shown",
            Page::End => "When a video ends",
            Page::Favorites => "Favorites",
            Page::Volume => "Volume",
        }
    }

    fn parent(self) -> Page {
        match self {
            Page::File | Page::Jump | Page::Repeat | Page::View | Page::End | Page::Favorites | Page::Volume => Page::All,
            Page::Recent => Page::File,
            Page::Chapters => Page::Jump,
            _ => Page::Main,
        }
    }

    /// The commands listed on each page. The test below checks none is left out.
    pub fn commands(self) -> &'static [Cmd] {
        use Cmd::*;
        match self {
            Page::Main => &[Open, ShowInFolder, CardFootage, OpenUrl, SaveImageAuto, DarkMode, Shortcuts],
            Page::Speed => &[RateDown, RateReset, RateUp],
            Page::Audio => &[AudioNext, AudioPrev, AudioDelayUp, AudioDelayDown],
            Page::Subtitles => &[LoadSubtitle, SubToggle, SubNext, SubPrev, SubDelayUp, SubDelayDown],
            Page::Record => &[RecordScreen, RecordCamera, RecordSound, StopRecording],
            Page::All => &[Options, About],
            Page::File => &[QuickOpen, OpenFolder, Reopen, Close, SaveImage, Properties, Exit],
            Page::Jump => &[PlayPause, Play, Pause, Stop, Previous, Next, PreviousFile, NextFile, GoTo, Restart,
                SeekBack, SeekForward, SeekBackLarge, SeekForwardLarge, KeyBack, KeyForward],
            Page::Repeat => &[SetA, SetB, ClearAB, FrameStep, FrameBack],
            Page::View => &[Fullscreen, TogglePlaylist, ToggleControls, ToggleSeek, ToggleInfo, ToggleStats,
                PresetMinimal, PresetCompact, PresetNormal, Zoom50, Zoom100, Zoom200, OnTop, ToggleMenu],
            Page::Volume => &[VolumeUp, VolumeDown, Mute],
            Page::Favorites => &[AddFavorite],
            Page::Picture | Page::Recent | Page::Chapters | Page::End => &[],
        }
    }
}

/// Actions that the menu stays open for, so they can be pressed repeatedly.
fn repeatable(cmd: Cmd) -> bool {
    use Cmd::*;
    matches!(cmd, RateUp | RateDown | RateReset | AudioDelayUp | AudioDelayDown | SubDelayUp | SubDelayDown | VolumeUp
        | VolumeDown | Mute | FrameStep | FrameBack | SeekBack | SeekForward | SeekBackLarge | SeekForwardLarge | KeyBack
        | KeyForward | DarkMode | ToggleControls | ToggleSeek | ToggleInfo | ToggleStats | TogglePlaylist | ToggleMenu
        | OnTop | SubToggle | AudioNext | AudioPrev | SubNext | SubPrev)
}

pub struct Menu {
    pub open: bool,
    page: Page,
    since: Instant,
    /// +1 slides in from the right, -1 from the left
    direction: f32,
}

impl Default for Menu {
    fn default() -> Self {
        Menu { open: false, page: Page::Main, since: Instant::now(), direction: 0.0 }
    }
}

impl Menu {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.page = Page::Main;
            self.direction = 0.0;
        }
    }

    pub fn show_page(&mut self, page: Page) {
        self.direction = if page == self.page.parent() { -1.0 } else { 1.0 };
        self.page = page;
        self.since = Instant::now();
        self.open = true;
    }
}

enum Act {
    Go(Page),
    Run(Cmd),
    Speed(f64),
    Set(&'static str, String),
    Add(&'static str, &'static str),
    Rotate,
    Open(String),
    Seek(f64),
    After(AfterPlay),
    Microphone,
    Computer,
    ClearRecent,
    Forget(String),
    Unfavorite(usize),
}

#[derive(PartialEq)]
enum Mark {
    None,
    Chevron,
    Tick,
    Switch(bool),
}

const ROW: f32 = 35.0;

fn row(ui: &mut Ui, pal: Palette, label: &str, small: &str, mark: Mark) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 11.0, pal.hover);
    }
    let mut right = rect.right() - 12.0;
    match mark {
        Mark::Chevron => {
            icon(painter, Icon::Chevron, pos2(right - 6.0, rect.center().y), 0.6, pal.soft);
            right -= 20.0;
        }
        Mark::Tick => {
            icon(painter, Icon::Check, pos2(right - 6.0, rect.center().y), 0.7, pal.accent);
            right -= 20.0;
        }
        Mark::Switch(on) => {
            let track = Rect::from_center_size(pos2(right - 18.0, rect.center().y), vec2(36.0, 22.0));
            let t = ui.ctx().animate_bool_with_time(response.id, on, 0.2);
            painter.rect_filled(track, 11.0, if on { pal.accent } else { pal.line });
            painter.circle(pos2(track.left() + 11.0 + 14.0 * t, track.center().y), 9.0, Color32::WHITE, Stroke::NONE);
            right -= 46.0;
        }
        Mark::None => {}
    }
    let small_width = painter
        .text(pos2(right, rect.center().y), Align2::RIGHT_CENTER, small, FontId::proportional(12.0), pal.soft)
        .width();
    let clip = Rect::from_min_max(rect.min, pos2(right - small_width - 8.0, rect.bottom()));
    painter.with_clip_rect(clip.intersect(painter.clip_rect())).text(
        pos2(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(14.0), pal.ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.clicked()
}

fn heading(ui: &mut Ui, pal: Palette, text: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text).size(11.0).color(pal.soft));
}

/// Friendlier words than the menu-bar names, where the design asked for them.
fn words(cmd: Cmd) -> &'static str {
    match cmd {
        Cmd::Open => "Open a video",
        Cmd::OpenUrl => "Open a web link",
        Cmd::SaveImageAuto => "Save a snapshot",
        Cmd::DarkMode => "Dark mode",
        Cmd::Shortcuts => "Help and shortcuts",
        Cmd::Options => "Settings",
        Cmd::CardFootage => "Card footage",
        // a positive delay plays later, which is the cure for "too early"
        Cmd::AudioDelayUp => "Sound comes too early",
        Cmd::AudioDelayDown => "Sound comes too late",
        Cmd::SubDelayUp => "Subtitles come too early",
        Cmd::SubDelayDown => "Subtitles come too late",
        _ => entry(cmd).label,
    }
}

/// Rows for this page's commands.
fn command_rows(ui: &mut Ui, app: &App, pal: Palette, page: Page, act: &mut Option<Act>) {
    use Cmd::*;
    for &cmd in page.commands() {
        let s = &app.settings;
        let state = match cmd {
            DarkMode => Some(s.dark),
            ToggleControls => Some(s.show_bar),
            ToggleSeek => Some(s.show_timeline),
            ToggleInfo => Some(s.information),
            ToggleStats => Some(s.statistics),
            TogglePlaylist => Some(s.playlist),
            ToggleMenu => Some(s.classic_menu),
            OnTop => Some(s.on_top),
            Mute => Some(s.mute),
            Fullscreen => Some(app.fullscreen),
            _ => None,
        };
        // Only offer what makes sense right now.
        if cmd == ShowInFolder && app.current_file().is_none_or(|f| f.contains("://")) {
            continue;
        }
        if matches!(cmd, StopRecording | RecordScreen | RecordCamera | RecordSound) && (cmd == StopRecording) == app.recording.is_none() {
            continue;
        }
        let mark = state.map_or(Mark::None, Mark::Switch);
        let keys = if state.is_some() { String::new() } else { shortcut_text(cmd) };
        if row(ui, pal, words(cmd), &keys, mark) {
            *act = Some(Act::Run(cmd));
        }
    }
}

fn go(ui: &mut Ui, pal: Palette, page: Page, small: &str, act: &mut Option<Act>) {
    if row(ui, pal, page.title(), small, Mark::Chevron) {
        *act = Some(Act::Go(page));
    }
}

fn tracks(ui: &mut Ui, app: &App, pal: Palette, kind: &str, property: &'static str, act: &mut Option<Act>) {
    let mut any = false;
    for track in app.status.tracks.iter().filter(|t| t.kind == kind) {
        any = true;
        let mark = if track.selected { Mark::Tick } else { Mark::None };
        if row(ui, pal, &track.label, "", mark) {
            *act = Some(Act::Set(property, track.id.clone()));
        }
    }
    if !any {
        heading(ui, pal, "This video has none");
    }
}

fn page_body(ui: &mut Ui, app: &mut App, pal: Palette, page: Page, act: &mut Option<Act>) {
    match page {
        Page::Main => {
            command_rows(ui, app, pal, page, act);
            ui.separator();
            let speed = if (app.status.speed - 1.0).abs() < 0.01 || !app.status.loaded { "Normal".to_string() } else { format!("{:.2}×", app.status.speed) };
            go(ui, pal, Page::Speed, &speed, act);
            go(ui, pal, Page::Audio, "", act);
            go(ui, pal, Page::Subtitles, "", act);
            go(ui, pal, Page::Picture, "", act);
            if crate::platform::LINUX_EXTRAS {
                go(ui, pal, Page::Record, if app.recording.is_some() { "Recording" } else { "" }, act);
            }
            go(ui, pal, Page::All, "", act);
        }
        Page::Speed => {
            for (label, value) in [("Half speed", 0.5), ("Normal", 1.0), ("A bit faster", 1.25), ("Fast", 1.5), ("Twice as fast", 2.0)] {
                let mark = if app.status.loaded && (app.status.speed - value).abs() < 0.01 { Mark::Tick } else { Mark::None };
                if row(ui, pal, label, &format!("{value}×"), mark) {
                    *act = Some(Act::Speed(value));
                }
            }
            ui.separator();
            command_rows(ui, app, pal, page, act);
        }
        Page::Audio => {
            tracks(ui, app, pal, "audio", "aid", act);
            ui.separator();
            command_rows(ui, app, pal, page, act);
        }
        Page::Subtitles => {
            tracks(ui, app, pal, "sub", "sid", act);
            if row(ui, pal, "No subtitles", "", Mark::None) {
                *act = Some(Act::Set("sid", "no".into()));
            }
            ui.separator();
            command_rows(ui, app, pal, page, act);
        }
        Page::Picture => {
            for (label, keep, crop) in [("Fit the window", "yes", "0"), ("Stretch to the window", "no", "0"), ("Fill the window (crop)", "yes", "1")] {
                if row(ui, pal, label, "", Mark::None) {
                    app.mpv.set("keepaspect", keep);
                    app.mpv.set("panscan", crop);
                }
            }
            heading(ui, pal, "Shape");
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [("Original", "-1"), ("4:3", "4:3"), ("5:4", "5:4"), ("16:9", "16:9"), ("2.35:1", "2.35:1")] {
                    if ui.button(label).clicked() {
                        *act = Some(Act::Set("video-aspect-override", value.into()));
                    }
                }
            });
            heading(ui, pal, "Zoom, move and turn");
            ui.horizontal_wrapped(|ui| {
                for (label, name, by) in [
                    ("Zoom in", "video-zoom", "0.1"), ("Zoom out", "video-zoom", "-0.1"), ("Left", "video-pan-x", "-0.02"),
                    ("Right", "video-pan-x", "0.02"), ("Up", "video-pan-y", "-0.02"), ("Down", "video-pan-y", "0.02"),
                ] {
                    if ui.button(label).clicked() {
                        *act = Some(Act::Add(name, by));
                    }
                }
                if ui.button("Rotate").clicked() {
                    *act = Some(Act::Rotate);
                }
                if ui.button("Reset").clicked() {
                    for name in ["video-zoom", "video-pan-x", "video-pan-y", "video-rotate"] {
                        app.mpv.set(name, "0");
                    }
                }
            });
            heading(ui, pal, "Colour");
            for name in ["brightness", "contrast", "saturation", "hue"] {
                let mut value = app.mpv.number(name).unwrap_or(0.0);
                if ui.add(egui::Slider::new(&mut value, -100.0..=100.0).integer().text(name)).changed() {
                    app.mpv.set(name, value.round());
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Reset colour").clicked() {
                    for name in ["brightness", "contrast", "saturation", "hue"] {
                        app.mpv.set(name, "0");
                    }
                }
                if ui.button("Deinterlace").clicked() {
                    app.mpv.command(&["cycle", "deinterlace"]);
                }
            });
        }
        Page::Record => {
            command_rows(ui, app, pal, page, act);
            if app.recording.is_none() {
                ui.separator();
                if row(ui, pal, "Include microphone", "", Mark::Switch(app.settings.record_microphone)) {
                    *act = Some(Act::Microphone);
                }
                if row(ui, pal, "Include computer sound", "", Mark::Switch(app.settings.record_computer)) {
                    *act = Some(Act::Computer);
                }
            }
            heading(ui, pal, "Saved in Videos/lightplay and Music/lightplay");
        }
        Page::All => {
            go(ui, pal, Page::File, "", act);
            go(ui, pal, Page::Jump, "", act);
            go(ui, pal, Page::Repeat, "", act);
            go(ui, pal, Page::Volume, "", act);
            go(ui, pal, Page::View, "", act);
            go(ui, pal, Page::End, "", act);
            go(ui, pal, Page::Favorites, "", act);
            ui.separator();
            command_rows(ui, app, pal, page, act);
        }
        Page::File => {
            go(ui, pal, Page::Recent, "", act);
            command_rows(ui, app, pal, page, act);
        }
        Page::Recent => {
            for file in &app.settings.recent {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if ui.small_button("✖").on_hover_text("Take it off this list. The file stays.").clicked() {
                        *act = Some(Act::Forget(file.clone()));
                    }
                    if row(ui, pal, &file_name(file), "", Mark::None) {
                        *act = Some(Act::Open(file.clone()));
                    }
                });
            }
            if app.settings.recent.is_empty() {
                heading(ui, pal, "Nothing yet");
            } else if row(ui, pal, "Clear this list", "", Mark::None) {
                *act = Some(Act::ClearRecent);
            }
        }
        Page::Jump => {
            go(ui, pal, Page::Chapters, "", act);
            command_rows(ui, app, pal, page, act);
        }
        Page::Chapters => {
            for (time, title) in &app.status.chapters {
                if row(ui, pal, title, &format_time(*time), Mark::None) {
                    *act = Some(Act::Seek(*time));
                }
            }
            if app.status.chapters.is_empty() {
                heading(ui, pal, "This video has none");
            }
        }
        Page::End => {
            for (value, label) in AfterPlay::ALL {
                let mark = if app.settings.after_play == value { Mark::Tick } else { Mark::None };
                if row(ui, pal, label, "", mark) {
                    *act = Some(Act::After(value));
                }
            }
        }
        Page::Favorites => {
            command_rows(ui, app, pal, page, act);
            ui.separator();
            for (i, file) in app.settings.favorites.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if ui.small_button("✖").on_hover_text("Remove").clicked() {
                        *act = Some(Act::Unfavorite(i));
                    }
                    if row(ui, pal, &file_name(file), "", Mark::None) {
                        *act = Some(Act::Open(file.clone()));
                    }
                });
            }
        }
        Page::View | Page::Repeat | Page::Volume => command_rows(ui, app, pal, page, act),
    }
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Draw the menu above the bottom bar. Returns the area it covers.
pub fn show(ctx: &egui::Context, app: &mut App, bottom: f32) -> Option<Rect> {
    let t = ease(ctx.animate_bool_with_time(egui::Id::new("more-open"), app.menu.open, 0.22));
    if t <= 0.0 {
        return None;
    }
    let pal = palette(app.settings.dark);
    let screen = ctx.screen_rect();
    let width = 306.0_f32.min(screen.width() - 20.0);
    let page = app.menu.page;
    let slide = ease((app.menu.since.elapsed().as_secs_f32() / 0.26).min(1.0));
    if slide < 1.0 {
        ctx.request_repaint();
    }
    let height = (screen.height() - bottom - 56.0).max(120.0);
    let mut act = None;
    let area = egui::Area::new(egui::Id::new("more"))
        .order(egui::Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-12.0, -bottom - 6.0 + (1.0 - t) * 12.0))
        .show(ctx, |ui| {
            ui.multiply_opacity(t);
            egui::Frame::popup(ui.style()).corner_radius(18.0).inner_margin(8.0).show(ui, |ui| {
                ui.set_width(width - 18.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                if page != Page::Main && row(ui, pal, &format!("‹  {}", page.title()), "", Mark::None) {
                    act = Some(Act::Go(page.parent()));
                }
                if page != Page::Main {
                    ui.separator();
                }
                egui::ScrollArea::vertical().id_salt(page.title()).max_height(height).min_scrolled_height(height).show(ui, |ui| {
                    ui.set_width(width - 18.0);
                    ui.multiply_opacity(if app.menu.direction == 0.0 { 1.0 } else { slide });
                    ui.horizontal_top(|ui| {
                        ui.add_space((1.0 - slide) * 60.0 * app.menu.direction.max(0.0));
                        ui.vertical(|ui| page_body(ui, app, pal, page, &mut act));
                    });
                });
            });
        });
    if let Some(act) = act.filter(|_| app.menu.open) {
        perform(ctx, app, act);
    }
    Some(area.response.rect)
}

fn perform(ctx: &egui::Context, app: &mut App, act: Act) {
    match act {
        Act::Go(page) => app.menu.show_page(page),
        Act::Run(cmd) => {
            if !repeatable(cmd) {
                app.menu.open = false;
            }
            app.run(ctx, cmd);
        }
        Act::Speed(value) => app.set_speed(value),
        Act::Set(name, value) => app.mpv.set(name, value),
        Act::Add(name, by) => app.mpv.command(&["add", name, by]),
        Act::Rotate => app.mpv.command(&["cycle-values", "video-rotate", "90", "180", "270", "0"]),
        Act::Open(file) => {
            app.menu.open = false;
            app.open(vec![file]);
        }
        Act::Seek(time) => app.seek_to(time, true),
        Act::After(value) => app.settings.after_play = value,
        Act::Microphone => app.settings.record_microphone ^= true,
        Act::Computer => app.settings.record_computer ^= true,
        Act::Forget(file) => app.settings.forget_recent(&file),
        Act::ClearRecent => {
            app.settings.recent.clear();
            app.settings.positions.clear();
        }
        Act::Unfavorite(i) => {
            app.settings.favorites.remove(i);
        }
    }
    app.settings.save();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::TABLE;

    #[test]
    fn every_command_is_reachable_from_the_more_menu() {
        use Page::*;
        let pages = [Main, Speed, Audio, Subtitles, Picture, Record, All, File, Recent, Jump, Chapters, Repeat, View, End, Favorites, Volume];
        for e in TABLE {
            assert!(pages.iter().any(|p| p.commands().contains(&e.cmd)), "{:?} is on no page", e.cmd);
        }
    }
}
