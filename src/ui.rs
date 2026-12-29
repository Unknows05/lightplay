//! The window: menu bar, video, seek bar, controls, status line and dialogs.

use crate::app::{file_name, format_time, has_ext, parse_time, App, Dialog, SUB_EXT};
use crate::commands::{entry, lookup, shortcut_text, Cmd, TABLE};
use crate::more::Page;
use crate::theme::{self, Palette};
use crate::widgets::{self, Icon};
use crate::settings::AfterPlay;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, Ui, ViewportCommand};
use std::time::{Duration, Instant};

/// A menu entry for a command, showing its shortcut.
fn item(ui: &mut Ui, app: &mut App, cmd: Cmd) {
    let button = egui::Button::new(entry(cmd).label).shortcut_text(shortcut_text(cmd));
    if ui.add(button).clicked() {
        ui.close_menu();
        app.run(ui.ctx(), cmd);
    }
}

fn items(ui: &mut Ui, app: &mut App, cmds: &[Cmd]) {
    for &cmd in cmds {
        item(ui, app, cmd);
    }
}

fn check(ui: &mut Ui, app: &mut App, on: bool, cmd: Cmd) {
    let mark = if on { "✔ " } else { "     " };
    let button = egui::Button::new(format!("{mark}{}", entry(cmd).label)).shortcut_text(shortcut_text(cmd));
    if ui.add(button).clicked() {
        ui.close_menu();
        app.run(ui.ctx(), cmd);
    }
}

/// A menu entry that just sets one mpv property.
fn property(ui: &mut Ui, app: &App, label: &str, name: &str, value: &str) {
    if ui.button(label).clicked() {
        app.mpv.set(name, value);
        ui.close_menu();
    }
}

fn file_menu(ui: &mut Ui, app: &mut App) {
    use Cmd::*;
    items(ui, app, &[QuickOpen, Open, OpenFolder, OpenUrl]);
    ui.menu_button("Recent Files", |ui| {
        if app.settings.recent.is_empty() {
            ui.label("(empty)");
        }
        for file in app.settings.recent.clone() {
            if ui.button(file_name(&file)).on_hover_text(&file).clicked() {
                ui.close_menu();
                app.open(vec![file]);
            }
        }
        ui.separator();
        if ui.button("Clear list").clicked() {
            app.settings.recent.clear();
            app.settings.positions.clear();
            app.settings.save();
            ui.close_menu();
        }
    });
    items(ui, app, &[Reopen, Close]);
    ui.separator();
    items(ui, app, &[SaveImage, SaveImageAuto, LoadSubtitle]);
    ui.separator();
    items(ui, app, &[Properties, Exit]);
}

fn view_menu(ui: &mut Ui, app: &mut App) {
    use Cmd::*;
    let s = app.settings.clone();
    for (on, cmd) in [
        (s.classic_menu, ToggleMenu), (s.show_timeline, ToggleSeek), (s.show_bar, ToggleControls),
        (s.information, ToggleInfo), (s.statistics, ToggleStats), (s.playlist, TogglePlaylist),
    ] {
        check(ui, app, on, cmd);
    }
    ui.menu_button("Presets", |ui| items(ui, app, &[PresetMinimal, PresetCompact, PresetNormal]));
    ui.separator();
    check(ui, app, app.fullscreen, Fullscreen);
    ui.menu_button("Zoom", |ui| items(ui, app, &[Zoom50, Zoom100, Zoom200]));
    ui.menu_button("Video Frame", |ui| {
        if ui.button("Keep Aspect Ratio").clicked() {
            app.mpv.set("keepaspect", "yes");
            app.mpv.set("panscan", "0");
            ui.close_menu();
        }
        property(ui, app, "Stretch to Window", "keepaspect", "no");
        property(ui, app, "Crop to Fill Window", "panscan", "1");
        ui.separator();
        for (label, value) in [("Original", "-1"), ("4:3", "4:3"), ("5:4", "5:4"), ("16:9", "16:9"), ("2.35:1", "2.35:1")] {
            property(ui, app, label, "video-aspect-override", value);
        }
    });
    ui.menu_button("Pan and Rotate", |ui| {
        for (label, name, by) in [
            ("Zoom In", "video-zoom", "0.1"), ("Zoom Out", "video-zoom", "-0.1"),
            ("Move Left", "video-pan-x", "-0.02"), ("Move Right", "video-pan-x", "0.02"),
            ("Move Up", "video-pan-y", "-0.02"), ("Move Down", "video-pan-y", "0.02"),
        ] {
            if ui.button(label).clicked() {
                app.mpv.command(&["add", name, by]);
            }
        }
        if ui.button("Rotate 90°").clicked() {
            app.mpv.command(&["cycle-values", "video-rotate", "90", "180", "270", "0"]);
        }
        if ui.button("Reset").clicked() {
            for name in ["video-zoom", "video-pan-x", "video-pan-y", "video-rotate"] {
                app.mpv.set(name, "0");
            }
            ui.close_menu();
        }
    });
    ui.separator();
    check(ui, app, app.settings.on_top, OnTop);
    item(ui, app, Options);
}

fn tracks(ui: &mut Ui, app: &App, kind: &str, property: &str) {
    let list: Vec<_> = app.status.tracks.iter().filter(|t| t.kind == kind).cloned().collect();
    if list.is_empty() {
        ui.label("(none)");
        return;
    }
    for track in list {
        if ui.radio(track.selected, &track.label).clicked() {
            app.mpv.set(property, &track.id);
            ui.close_menu();
        }
    }
}

fn play_menu(ui: &mut Ui, app: &mut App) {
    use Cmd::*;
    items(ui, app, &[PlayPause, Stop, FrameStep, FrameBack]);
    ui.separator();
    items(ui, app, &[RateDown, RateReset, RateUp]);
    ui.menu_button("Jump", |ui| {
        items(ui, app, &[SeekBack, SeekForward, SeekBackLarge, SeekForwardLarge, KeyBack, KeyForward, Restart, GoTo]);
    });
    ui.menu_button("A-B Repeat", |ui| items(ui, app, &[SetA, SetB, ClearAB]));
    ui.separator();
    ui.menu_button("Audio", |ui| {
        tracks(ui, app, "audio", "aid");
        ui.separator();
        items(ui, app, &[AudioNext, AudioPrev, AudioDelayUp, AudioDelayDown]);
    });
    ui.menu_button("Subtitles", |ui| {
        if ui.button("Off").clicked() {
            app.mpv.set("sid", "no");
            ui.close_menu();
        }
        tracks(ui, app, "sub", "sid");
        ui.separator();
        items(ui, app, &[LoadSubtitle, SubToggle, SubNext, SubPrev, SubDelayUp, SubDelayDown]);
    });
    ui.menu_button("Picture", |ui| {
        for name in ["brightness", "contrast", "saturation", "hue"] {
            ui.horizontal(|ui| {
                let mut value = app.mpv.number(name).unwrap_or(0.0);
                if ui.add(egui::Slider::new(&mut value, -100.0..=100.0).integer().text(name)).changed() {
                    app.mpv.set(name, value.round());
                }
            });
        }
        if ui.button("Reset").clicked() {
            for name in ["brightness", "contrast", "saturation", "hue"] {
                app.mpv.set(name, "0");
            }
        }
        if ui.button("Deinterlace on / off").clicked() {
            app.mpv.command(&["cycle", "deinterlace"]);
        }
    });
    ui.separator();
    items(ui, app, &[VolumeUp, VolumeDown]);
    check(ui, app, app.settings.mute, Mute);
    ui.menu_button("After Playback", |ui| {
        for (value, label) in AfterPlay::ALL {
            if ui.radio_value(&mut app.settings.after_play, value, label).clicked() {
                app.settings.save();
                ui.close_menu();
            }
        }
    });
}

fn navigate_menu(ui: &mut Ui, app: &mut App) {
    use Cmd::*;
    items(ui, app, &[Previous, Next, PreviousFile, NextFile, GoTo]);
    ui.menu_button("Chapters", |ui| {
        if app.status.chapters.is_empty() {
            ui.label("(none)");
        }
        for (time, title) in app.status.chapters.clone() {
            if ui.button(format!("{}  {title}", format_time(time))).clicked() {
                app.seek_to(time, true);
                ui.close_menu();
            }
        }
    });
}

fn favorites_menu(ui: &mut Ui, app: &mut App) {
    item(ui, app, Cmd::AddFavorite);
    ui.separator();
    for (i, file) in app.settings.favorites.clone().into_iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.button("🗑").on_hover_text("Remove").clicked() {
                app.settings.favorites.remove(i);
                app.settings.save();
                ui.close_menu();
            }
            if ui.button(file_name(&file)).on_hover_text(&file).clicked() {
                ui.close_menu();
                app.open(vec![file.clone()]);
            }
        });
    }
}

fn record_menu(ui: &mut Ui, app: &mut App) {
    use Cmd::*;
    if app.recording.is_some() {
        item(ui, app, StopRecording);
    } else {
        items(ui, app, &[RecordScreen, RecordCamera, RecordSound]);
    }
    ui.separator();
    ui.add_enabled_ui(app.recording.is_none(), |ui| {
        let mic = ui.checkbox(&mut app.settings.record_microphone, "Include microphone").changed();
        let computer = ui.checkbox(&mut app.settings.record_computer, "Include computer sound").changed();
        if mic || computer {
            app.settings.save();
        }
    });
    ui.separator();
    ui.label("Saved in Videos/lightplay and Music/lightplay");
}

fn all_menus(ui: &mut Ui, app: &mut App) {
    ui.menu_button("File", |ui| file_menu(ui, app));
    ui.menu_button("View", |ui| view_menu(ui, app));
    ui.menu_button("Play", |ui| play_menu(ui, app));
    ui.menu_button("Navigate", |ui| navigate_menu(ui, app));
    ui.menu_button("Favorites", |ui| favorites_menu(ui, app));
    if crate::platform::LINUX_EXTRAS {
        ui.menu_button("Record", |ui| record_menu(ui, app));
    }
    ui.menu_button("Help", |ui| items(ui, app, &[Cmd::Shortcuts, Cmd::About]));
}

fn info_rows(ui: &mut Ui, id: &str, rows: &[(&str, Option<String>)]) {
    egui::Grid::new(id).num_columns(2).show(ui, |ui| {
        for (name, value) in rows {
            if let Some(value) = value {
                ui.label(*name);
                ui.add(egui::Label::new(value).wrap());
                ui.end_row();
            }
        }
    });
}

fn information(ui: &mut Ui, app: &App) {
    info_rows(ui, "information", &[
        ("Title", app.mpv.get("media-title")),
        ("Artist", app.mpv.get("metadata/by-key/artist")),
        ("Album", app.mpv.get("metadata/by-key/album")),
        ("File", app.current_file().map(str::to_string)),
    ]);
}

fn statistics(ui: &mut Ui, app: &App) {
    let m = &app.mpv;
    info_rows(ui, "statistics", &[
        ("Video", m.get("video-codec")),
        ("Audio", m.get("audio-codec")),
        ("Size", m.get("width").zip(m.get("height")).map(|(w, h)| format!("{w} x {h}"))),
        ("Frame rate", m.number("container-fps").map(|f| format!("{f:.3} fps"))),
        ("Sound", m.number("audio-params/samplerate").map(|r| format!("{r:.0} Hz, {}", m.get("audio-params/channels").unwrap_or_default()))),
        ("Decoder", m.get("hwdec-current").map(|h| if h == "no" { "software".to_string() } else { format!("hardware ({h})") })),
        ("Dropped frames", m.get("frame-drop-count")),
        ("Video bit rate", m.number("video-bitrate").map(|b| format!("{:.0} kb/s", b / 1000.0))),
        ("Audio bit rate", m.number("audio-bitrate").map(|b| format!("{:.0} kb/s", b / 1000.0))),
    ]);
}

/// The right-click line that opens the file's folder.
pub fn folder_item(ui: &mut Ui, file: &str) {
    if !file.contains("://") && ui.button("Show in folder").clicked() {
        crate::platform::show_in_folder(std::path::Path::new(file));
        ui.close_menu();
    }
}

fn playlist(ui: &mut Ui, app: &mut App) {
    ui.horizontal(|ui| {
        if ui.button("Add...").clicked() {
            app.pick_files(ui.ctx(), true);
        }
        if ui.button("Save...").clicked() {
            app.save_playlist(ui.ctx());
        }
        if ui.button("Clear").clicked() {
            app.close_file();
        }
    });
    ui.separator();
    let mut play = None;
    let mut remove = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (i, file) in app.playlist.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("✖").on_hover_text("Remove").clicked() {
                    remove = Some(i);
                }
                let label = egui::SelectableLabel::new(i == app.current, file_name(file));
                let response = ui.add(label).on_hover_text(file);
                response.context_menu(|ui| folder_item(ui, file));
                if response.double_clicked() {
                    play = Some(i);
                }
            });
        }
    });
    if let Some(i) = remove {
        app.remove_from_playlist(i);
    } else if let Some(i) = play {
        app.play_index(i);
    }
}

fn default_player(app: &mut App) {
    let done = crate::system::make_default_player();
    app.say(if done { "LightPlay now opens your videos" } else { "Could not change the default player" });
}

fn add_to_applications(app: &mut App) {
    match crate::system::install_package() {
        Ok(()) => app.say("LightPlay is now in your applications"),
        Err(e) => app.say(format!("Could not add LightPlay: {e}")),
    }
}

/// A downloaded single-file package is not in the applications yet: offer once.
fn ask_install(ctx: &egui::Context, app: &mut App, pal: Palette) {
    if app.settings.asked_install || crate::platform::package().is_none() || crate::system::installed() {
        return;
    }
    egui::Window::new("Add to your applications?")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label("Then you can find LightPlay like any other app, without the downloaded file.");
            ui.horizontal(|ui| {
                let yes = widgets::primary(ui, pal, "Add LightPlay").clicked();
                if yes {
                    add_to_applications(app);
                }
                if yes || ui.button("Not now").clicked() {
                    app.settings.asked_install = true;
                    app.settings.save();
                }
            });
        });
}

/// Asked once, on first opening.
fn ask_default(ctx: &egui::Context, app: &mut App, pal: Palette) {
    let waiting = crate::platform::package().is_some() && !crate::system::installed();
    if !crate::platform::LINUX_EXTRAS || app.settings.asked_default || app.footage.is_some() || waiting {
        return;
    }
    egui::Window::new("Default video player")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label("Open your videos with LightPlay from now on?");
            ui.label(egui::RichText::new("You can also do this later in Settings.").color(pal.soft));
            ui.horizontal(|ui| {
                let yes = widgets::primary(ui, pal, "Yes, use LightPlay").clicked();
                if yes {
                    default_player(app);
                }
                if yes || ui.button("Not now").clicked() {
                    app.settings.asked_default = true;
                    app.settings.save();
                }
            });
        });
}

fn dialogs(ctx: &egui::Context, app: &mut App) {
    let pal = theme::palette(app.settings.dark);
    if app.dialog == Dialog::None {
        return;
    }
    let title = match app.dialog {
        Dialog::Url => "Open URL",
        Dialog::GoTo => "Go To",
        Dialog::Properties => "Properties",
        Dialog::Options => "Settings",
        Dialog::Shortcuts => "Keyboard Shortcuts",
        _ => "About LightPlay",
    };
    let mut open = true;
    let mut done = false;
    egui::Window::new(title)
        .collapsible(false)
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| match app.dialog {
            Dialog::Url | Dialog::GoTo => {
                let field = ui.add(egui::TextEdit::singleline(&mut app.input).margin(vec2(10.0, 6.0)));
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !enter {
                    field.request_focus();
                }
                if widgets::primary(ui, pal, "OK").clicked() || enter {
                    let text = app.input.trim().to_string();
                    if app.dialog == Dialog::Url {
                        if !text.is_empty() {
                            app.open(vec![text]);
                        }
                    } else if let Some(t) = parse_time(&text) {
                        app.seek_to(t, true);
                    }
                    done = true;
                }
            }
            Dialog::Properties => {
                information(ui, app);
                statistics(ui, app);
                info_rows(ui, "file", &[
                    ("Duration", Some(format_time(app.status.duration))),
                    ("Container", app.mpv.get("file-format")),
                    ("File size", app.mpv.number("file-size").map(|b| format!("{:.1} MB", b / 1e6))),
                ]);
                for track in &app.status.tracks {
                    ui.label(format!("{}: {}", track.kind, track.label));
                }
            }
            Dialog::Options => {
                ui.set_width(400.0);
                if crate::platform::LINUX_EXTRAS
                    && widgets::switch(ui, pal, &mut app.settings.card_watch, "Show an icon near the clock when a camera card is plugged in").changed()
                {
                    app.settings.save();
                    crate::system::apply_helper();
                }
                if widgets::switch(ui, pal, &mut app.settings.show_recent, "Show recently played on Home").changed() {
                    app.settings.save();
                }
                if crate::platform::LINUX_EXTRAS {
                    ui.separator();
                    if widgets::switch(ui, pal, &mut app.settings.record_icon, "Show a record button near the clock").changed() {
                        app.settings.save();
                        crate::system::apply_helper();
                    }
                    ui.label("Keys to start and stop recording the screen, anywhere:");
                    ui.horizontal_wrapped(|ui| {
                        for (keys, label) in [("", "Off"), ("<Control><Alt>r", "Ctrl+Alt+R"), ("<Control><Alt>s", "Ctrl+Alt+S"), ("<Super><Shift>r", "Super+Shift+R")] {
                            if ui.selectable_label(app.settings.record_hotkey == keys, label).clicked() {
                                match crate::system::set_hotkey(keys) {
                                    Ok(()) => app.settings.record_hotkey = keys.to_string(),
                                    Err(why) => app.say(why),
                                }
                            }
                        }
                    });
                    ui.separator();
                }
                if crate::platform::package().is_some() {
                    if !crate::system::installed() {
                        if ui.button("Add LightPlay to your applications").clicked() {
                            add_to_applications(app);
                        }
                    } else if ui.button("Remove LightPlay from your applications").clicked() {
                        crate::system::remove_package();
                        app.say("Removed. Your settings are kept.");
                    }
                }
                if crate::platform::LINUX_EXTRAS && ui.button("Make LightPlay the default video player").clicked() {
                    default_player(app);
                }
                ui.separator();
                let before_scale = app.settings.sub_scale;
                let before_hw = app.settings.hardware_decoding;
                let s = &mut app.settings;
                widgets::switch(ui, pal, &mut s.remember_position, "Remember position in each file");
                widgets::switch(ui, pal, &mut s.hardware_decoding, "Use graphics card to decode video");
                ui.add(egui::Slider::new(&mut s.seek_step, 1.0..=60.0).integer().text("seconds per jump"));
                ui.add(egui::Slider::new(&mut s.volume_step, 1.0..=20.0).integer().text("volume step"));
                ui.add(egui::Slider::new(&mut s.sub_scale, 0.5..=3.0).text("subtitle size"));
                ui.label("Folder for saved images");
                ui.add(egui::TextEdit::singleline(&mut s.screenshot_dir).margin(vec2(10.0, 6.0)));
                if s.sub_scale != before_scale {
                    app.mpv.set("sub-scale", app.settings.sub_scale);
                }
                if app.settings.hardware_decoding != before_hw {
                    app.mpv.set("hwdec", if app.settings.hardware_decoding { "vaapi-copy,auto-copy-safe" } else { "no" });
                }
                if widgets::primary(ui, pal, "Save").clicked() {
                    app.mpv.set("screenshot-dir", &app.settings.screenshot_dir);
                    app.settings.save();
                    done = true;
                }
            }
            Dialog::Shortcuts => {
                egui::ScrollArea::vertical().max_height(ui.ctx().screen_rect().height() - 120.0).show(ui, |ui| {
                    egui::Grid::new("keys").num_columns(2).striped(true).show(ui, |ui| {
                        for e in TABLE.iter().filter(|e| e.key.is_some()) {
                            ui.label(e.label);
                            ui.label(shortcut_text(e.cmd));
                            ui.end_row();
                        }
                    });
                });
            }
            _ => {
                ui.label(format!("LightPlay {}", env!("CARGO_PKG_VERSION")));
                ui.label("A video player for Linux, written in Rust.");
                ui.label("Video is decoded by libmpv. Licence: GPL-3.0-or-later.");
            }
        });
    if done || !open {
        app.dialog = Dialog::None;
        app.settings.save();
    }
}

fn keyboard(ctx: &egui::Context, app: &mut App) {
    if app.record_page.is_some() && !app.menu.open && app.dialog == Dialog::None {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && app.record_page.as_mut().is_some_and(|p| p.escape()) {
            app.record_page = None;
        }
        return;
    }
    let footage_shown = app.footage.is_some() && !app.footage_hidden;
    if footage_shown && !app.menu.open && app.dialog == Dialog::None {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && app.footage.as_mut().is_some_and(|f| f.escape()) {
            app.footage = None;
        }
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if app.menu.open {
            app.menu.open = false;
        } else if app.dialog != Dialog::None {
            app.dialog = Dialog::None;
        } else if app.fullscreen {
            app.run(ctx, Cmd::Fullscreen);
        }
        return;
    }
    // Only typing in a text box blocks shortcuts; a clicked button or slider must not.
    let typing = ctx.memory(|m| m.focused()).is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
    if app.dialog != Dialog::None || typing {
        return;
    }
    let mut run = Vec::new();
    ctx.input_mut(|input| {
        input.events.retain(|event| {
            let cmd = match event {
                // egui reports Ctrl+C as "copy", not as a key press
                egui::Event::Copy => Some(Cmd::Close),
                egui::Event::Key { key, pressed: true, modifiers, .. } => lookup(*modifiers, *key),
                _ => None,
            };
            run.extend(cmd);
            cmd.is_none()
        });
    });
    for cmd in run {
        app.run(ctx, cmd);
    }
}

fn dropped_files(ctx: &egui::Context, app: &mut App) {
    let dropped: Vec<String> = ctx.input(|i| {
        i.raw.dropped_files.iter().filter_map(|f| f.path.as_ref()).map(|p| p.to_string_lossy().into_owned()).collect()
    });
    let (subs, media): (Vec<String>, Vec<String>) = dropped.into_iter().partition(|p| has_ext(p, SUB_EXT));
    if !media.is_empty() {
        app.open(media);
    }
    for sub in subs {
        app.load_subtitle(&sub);
    }
}

const TITLE: f32 = 46.0;
const MAC: bool = cfg!(target_os = "macos");

/// Our own title bar: drag to move, double-click to maximise.
fn title_bar(ui: &mut Ui, app: &mut App, pal: Palette) {
    let rect = ui.max_rect();
    let maximised = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    // Added first, so the buttons on top of it take their own clicks.
    let drag = ui.interact(rect, egui::Id::new("title-drag"), Sense::click_and_drag());
    if drag.double_clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximised));
    } else if drag.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let inset = if MAC { 72.0 } else { 0.0 };
    widgets::logo(ui.painter(), Rect::from_center_size(pos2(rect.left() + inset + 25.0, rect.center().y), vec2(22.0, 22.0)));
    // Mac-style dots. Their signs appear while the pointer is over any of them.
    let dot = |i: usize| pos2(rect.right() - 20.0 - 22.0 * i as f32, rect.center().y);
    let over = ui.input(|i| i.pointer.hover_pos())
        .is_some_and(|p| Rect::from_two_pos(dot(0), dot(2)).expand(11.0).contains(p));
    for (i, (what, tip, fill)) in [
        (Icon::Close, "Close", Color32::from_rgb(0xff, 0x5f, 0x57)),
        (Icon::Maximise, "Maximise", Color32::from_rgb(0x28, 0xc8, 0x40)),
        (Icon::Minimise, "Minimise", Color32::from_rgb(0xfe, 0xbc, 0x2e)),
    ]
    .into_iter()
    .enumerate()
    .filter(|_| !MAC)
    {
        let area = Rect::from_center_size(dot(i), vec2(22.0, 30.0));
        let response = ui.interact(area, egui::Id::new(("title-button", i)), Sense::click()).on_hover_text(tip);
        let fill = if response.is_pointer_button_down_on() { fill.gamma_multiply(0.75) } else { fill };
        ui.painter().circle_filled(dot(i), 7.0, fill);
        if over {
            widgets::icon(ui.painter(), what, dot(i), 0.5, Color32::from_black_alpha(170));
        }
        if response.clicked() {
            let command = match i {
                0 => ViewportCommand::Close,
                1 => ViewportCommand::Maximized(!maximised),
                _ => ViewportCommand::Minimized(true),
            };
            ui.ctx().send_viewport_cmd(command);
        }
    }
    // Light or dark sits apart from the three window dots.
    let theme_at = if MAC { rect.right() - 24.0 } else { dot(2).x - 34.0 };
    let area = Rect::from_center_size(pos2(theme_at, rect.center().y), vec2(34.0, 34.0));
    let response = ui.interact(area, egui::Id::new("theme-button"), Sense::click()).on_hover_text("Light or dark");
    if response.hovered() {
        ui.painter().circle_filled(area.center(), 16.0, pal.hover);
    }
    let theme_icon = if app.settings.dark { Icon::Sun } else { Icon::Moon };
    widgets::icon(ui.painter(), theme_icon, area.center(), 0.72, pal.ink);
    if response.clicked() {
        app.run(ui.ctx(), Cmd::DarkMode);
    }
    let right = area.left();
    let watching = !app.on_home() && app.record_page.is_none() && app.footage.as_ref().is_none_or(|_| app.footage_hidden);
    let mut left = rect.left() + inset + 46.0;
    if watching {
        let area = Rect::from_min_size(pos2(left, rect.center().y - 15.0), vec2(72.0, 30.0));
        let response = ui.interact(area, egui::Id::new("home-button"), Sense::click()).on_hover_text("Back to Home");
        ui.painter().rect_filled(area, 15.0, if response.hovered() { pal.line } else { pal.hover });
        ui.painter().text(area.center(), Align2::CENTER_CENTER, "‹  Home", egui::FontId::proportional(14.0), pal.ink);
        if response.clicked() {
            app.go_home(ui.ctx());
        }
        left = area.right() + 12.0;
        // a clip from the card is playing: the card page is waiting
        if app.footage.is_some() {
            let back = Rect::from_min_size(pos2(left - 4.0, rect.center().y - 15.0), vec2(126.0, 30.0));
            let response = ui.interact(back, egui::Id::new("footage-button"), Sense::click());
            ui.painter().rect_filled(back, 15.0, if response.hovered() { pal.line } else { pal.hover });
            ui.painter().text(back.center(), Align2::CENTER_CENTER, "‹  Card footage", egui::FontId::proportional(14.0), pal.ink);
            if response.clicked() {
                app.show_footage(ui.ctx());
            }
            left = back.right() + 12.0;
        }
    }
    let name = if watching { app.current_file().map(file_name).unwrap_or_default() } else { "LightPlay".to_string() };
    let nav = !watching && rect.width() >= NAV_IN_TITLE;
    let end = if nav { rect.center().x - NAV / 2.0 - 8.0 } else { right - 8.0 };
    let clip = Rect::from_min_max(pos2(left, rect.top()), pos2(end.max(left), rect.bottom()));
    ui.painter().with_clip_rect(clip).text(pos2(clip.left(), rect.center().y), Align2::LEFT_CENTER, name,
        egui::FontId::proportional(14.0), pal.ink);
    if nav {
        nav_bar(ui, app, pal, rect.center());
    }
}

const NAV: f32 = 470.0;
const NAV_IN_TITLE: f32 = 880.0;

/// Home, Card footage, Record, Playlist and Settings, in one rounded bar.
fn nav_bar(ui: &mut Ui, app: &mut App, pal: Palette, centre: egui::Pos2) {
    let items = [("Home", 72.0), ("Card footage", 118.0), ("Record", 84.0), ("Playlist", 86.0), ("Settings", 90.0)];
    let shown = |i: usize| i != 2 || crate::platform::LINUX_EXTRAS;
    let width: f32 = items.iter().enumerate().filter(|(i, _)| shown(*i)).map(|(_, item)| item.1).sum::<f32>() + 12.0;
    let bar = Rect::from_center_size(centre, vec2(width, 38.0));
    ui.painter().rect(bar, 19.0, pal.panel, Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
    let on_footage = app.footage.is_some() && !app.footage_hidden;
    let mut x = bar.left() + 6.0;
    for (i, (label, w)) in items.into_iter().enumerate().filter(|(i, _)| shown(*i)) {
        let area = Rect::from_min_size(pos2(x, bar.top() + 4.0), vec2(w, 30.0));
        x += w;
        let response = ui.interact(area, egui::Id::new(("nav", i)), Sense::click());
        let on = match i {
            0 => app.on_home(),
            1 => on_footage,
            2 => app.record_page.is_some(),
            3 => app.settings.playlist,
            _ => false,
        };
        if on || response.hovered() {
            ui.painter().rect_filled(area, 15.0, if on { pal.accent } else { pal.hover });
        }
        ui.painter().text(area.center(), Align2::CENTER_CENTER, label, egui::FontId::proportional(14.0), if on { pal.on_accent } else { pal.ink });
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        if response.clicked() {
            match i {
                0 => app.go_home(ui.ctx()),
                1 => app.run(ui.ctx(), Cmd::CardFootage),
                2 => app.run(ui.ctx(), Cmd::RecordScreen),
                3 => app.run(ui.ctx(), Cmd::TogglePlaylist),
                _ => app.run(ui.ctx(), Cmd::Options),
            }
        }
    }
}

/// Without system decorations the window edges have to be handled here.
fn resize_edges(ctx: &egui::Context) {
    let (maximised, pointer, pressed) = ctx.input(|i| {
        (i.viewport().maximized.unwrap_or(false), i.pointer.latest_pos(), i.pointer.primary_pressed())
    });
    let Some(p) = pointer.filter(|_| !maximised) else { return };
    let r = ctx.screen_rect();
    let edge = 6.0;
    let (w, e) = (p.x < r.left() + edge, p.x > r.right() - edge);
    let (n, s) = (p.y < r.top() + edge, p.y > r.bottom() - edge);
    use egui::{CursorIcon as C, ResizeDirection as D};
    let (direction, cursor) = match (n, s, w, e) {
        (true, _, true, _) => (D::NorthWest, C::ResizeNorthWest),
        (true, _, _, true) => (D::NorthEast, C::ResizeNorthEast),
        (_, true, true, _) => (D::SouthWest, C::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, C::ResizeSouthEast),
        (true, ..) => (D::North, C::ResizeNorth),
        (_, true, ..) => (D::South, C::ResizeSouth),
        (_, _, true, _) => (D::West, C::ResizeWest),
        (_, _, _, true) => (D::East, C::ResizeEast),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if pressed {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

fn timeline(ui: &mut Ui, app: &mut App, pal: Palette) {
    ui.horizontal(|ui| {
        let time = |t: f64| egui::RichText::new(format_time(t)).size(13.0).color(pal.soft);
        ui.label(time(app.status.time));
        let end = ui.painter().layout_no_wrap(format_time(app.status.duration), egui::FontId::proportional(13.0), pal.soft);
        let width = (ui.available_width() - end.size().x - ui.spacing().item_spacing.x - 2.0).max(40.0);
        let (rect, response) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click_and_drag());
        ui.label(time(app.status.duration));
        let grow = ui.ctx().animate_bool_with_time(response.id, response.hovered() || response.dragged(), 0.15);
        let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 5.0 + 3.0 * grow));
        let painter = ui.painter();
        painter.rect_filled(track, 4.0, pal.line);
        let duration = app.status.duration;
        if !app.status.loaded || duration <= 0.0 {
            return;
        }
        let x = |t: f64| track.left() + track.width() * (t / duration).clamp(0.0, 1.0) as f32;
        let now = x(app.status.time);
        painter.rect_filled(Rect::from_min_max(track.min, pos2(now, track.bottom())), 4.0, pal.accent);
        for (t, _) in &app.status.chapters {
            painter.vline(x(*t), track.y_range(), Stroke::new(1.5, pal.panel));
        }
        if grow > 0.0 {
            painter.circle_filled(pos2(now, track.center().y), 7.0 * grow, pal.accent);
        }
        let at = |p: egui::Pos2| ((p.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64 * duration;
        if let Some(p) = response.interact_pointer_pos() {
            if response.clicked() || response.drag_stopped() {
                app.seek_to(at(p), true);
            } else if response.dragged() && ui.input(|i| i.pointer.delta().x != 0.0) {
                app.seek_to(at(p), false);
            }
        }
        if let Some(p) = response.hover_pos() {
            response.on_hover_text_at_pointer(format_time(at(p)));
        }
    });
}

/// The bottom bar: files and sound on the left, play in the middle, the rest on the right.
fn bottom_bar(ui: &mut Ui, app: &mut App, pal: Palette) {
    if app.settings.show_timeline {
        timeline(ui, app, pal);
    }
    let width = ui.available_width();
    let words = width >= 900.0;
    let volume = width >= 700.0;
    let (row, _) = ui.allocate_exact_size(vec2(width, 58.0), Sense::hover());
    let child = |ui: &mut Ui, rect: Rect, layout: egui::Layout| {
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
        c.spacing_mut().item_spacing.x = if words { 2.0 } else { 0.0 };
        c
    };
    let has_video = !app.playlist.is_empty();
    let mut run = None;

    let middle = Rect::from_center_size(row.center(), vec2(166.0, row.height()));
    let mut ui_mid = child(ui, middle, egui::Layout::left_to_right(egui::Align::Center));
    ui_mid.spacing_mut().item_spacing.x = 8.0;
    ui_mid.add_enabled_ui(has_video, |ui| {
        ui.horizontal_centered(|ui| {
            if widgets::round(ui, pal, Icon::Rewind, "Back", 46.0, false).clicked() {
                run = Some(Cmd::SeekBack);
            }
            let playing = app.status.loaded && !app.status.paused;
            let (what, tip) = if playing { (Icon::Pause, "Pause") } else { (Icon::Play, "Play") };
            if widgets::round(ui, pal, what, tip, 56.0, true).clicked() {
                run = Some(Cmd::PlayPause);
            }
            if widgets::round(ui, pal, Icon::Forward, "Forward", 46.0, false).clicked() {
                run = Some(Cmd::SeekForward);
            }
        });
    });

    let left = Rect::from_min_max(row.min, pos2(middle.left() - 6.0, row.bottom()));
    let mut ui_left = child(ui, left, egui::Layout::left_to_right(egui::Align::Center));
    if widgets::tool(&mut ui_left, pal, Icon::Folder, "Open", false, words).clicked() {
        run = Some(Cmd::Open);
    }
    let (what, label) = if app.settings.mute { (Icon::Muted, "Muted") } else { (Icon::Sound, "Sound") };
    if widgets::tool(&mut ui_left, pal, what, label, app.settings.mute, words).clicked() {
        run = Some(Cmd::Mute);
    }
    if volume {
        let mut value = app.settings.volume;
        ui_left.spacing_mut().slider_width = 84.0;
        let slider = egui::Slider::new(&mut value, 0.0..=100.0).show_value(false).trailing_fill(true);
        if ui_left.add(slider).on_hover_text("Volume").changed() {
            app.set_volume(value);
        }
    }

    let right = Rect::from_min_max(pos2(middle.right() + 6.0, row.top()), row.max);
    let mut ui_right = child(ui, right, egui::Layout::right_to_left(egui::Align::Center));
    let more = widgets::tool(&mut ui_right, pal, Icon::More, "More", app.menu.open, words);
    app.more_button = more.rect;
    if more.clicked() {
        app.menu.toggle();
    }
    if widgets::tool(&mut ui_right, pal, Icon::Full, "Full screen", false, words).clicked() {
        run = Some(Cmd::Fullscreen);
    }
    // In a narrow window the Stop button needs room; both stay in More.
    let room = app.recording.is_none() || width >= 700.0;
    if room && widgets::tool(&mut ui_right, pal, Icon::Playlist, "Playlist", app.settings.playlist, words).clicked() {
        run = Some(Cmd::TogglePlaylist);
    }
    let has_subtitles = app.status.tracks.iter().any(|t| t.kind == "sub" && t.selected);
    let on = has_subtitles && app.status.subtitles_shown;
    if room && widgets::tool(&mut ui_right, pal, Icon::Subtitles, "Subtitles", on, words).clicked() {
        if has_subtitles {
            run = Some(Cmd::SubToggle);
        } else {
            // nothing to switch: show where subtitles are chosen or loaded
            app.menu.show_page(Page::Subtitles);
        }
    }
    if let Some((seconds, source)) = app.recording.as_ref().map(|r| (r.seconds(), r.source)) {
        let text = egui::RichText::new(format!("■ {}", format_time(seconds))).color(Color32::WHITE).strong();
        if ui_right.add(egui::Button::new(text).fill(theme::RED).corner_radius(16.0).min_size(vec2(72.0, 32.0)))
            .on_hover_text(format!("Stop recording {}", format!("{source:?}").to_lowercase()))
            .clicked()
        {
            run = Some(Cmd::StopRecording);
        }
    }
    if let Some(cmd) = run {
        app.run(ui.ctx(), cmd);
    }
}

fn video_area(ui: &mut Ui, app: &mut App) {
    let rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(rect, Sense::click());
    app.video.paint(ui, rect, app.mpv.clone());
    if (response.clicked() || response.double_clicked()) && std::mem::take(&mut app.swallow_click) {
        return;
    }
    if response.double_clicked() {
        app.run(ui.ctx(), Cmd::Fullscreen);
        app.run(ui.ctx(), Cmd::PlayPause); // undo the pause from the first click
    } else if response.clicked() && app.status.loaded {
        app.run(ui.ctx(), Cmd::PlayPause);
    }
    if response.secondary_clicked() {
        app.menu.toggle();
    }
    let scroll = ui.input(|i| i.raw_scroll_delta.y);
    if response.hovered() && scroll != 0.0 {
        app.run(ui.ctx(), if scroll > 0.0 { Cmd::VolumeUp } else { Cmd::VolumeDown });
    }
}

/// On Home, the way back to a video that is still open.
fn card_pill(ctx: &egui::Context, app: &mut App, pal: Palette, top: f32) {
    if app.fullscreen || !app.on_home() || app.current_file().is_none() {
        return;
    }
    egui::Area::new(egui::Id::new("card-pill")).anchor(Align2::LEFT_TOP, [12.0, top + 12.0]).show(ctx, |ui| {
        let text = egui::RichText::new("Back to video").strong().color(pal.on_accent);
        if ui.add(egui::Button::new(text).fill(pal.accent).corner_radius(18.0).min_size(vec2(0.0, 34.0))).clicked() {
            app.at_home = false;
        }
    });
}

/// A short message over the video, such as "Volume: 60%".
fn toast(ctx: &egui::Context, app: &App, top: f32) {
    let Some(text) = app.message() else { return };
    egui::Area::new(egui::Id::new("toast"))
        .anchor(Align2::CENTER_TOP, [0.0, top + 12.0])
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new().fill(Color32::from_black_alpha(200)).corner_radius(18.0).inner_margin(egui::Margin::symmetric(16, 8))
                .show(ui, |ui| ui.add(egui::Label::new(egui::RichText::new(text).color(Color32::WHITE)).extend()));
        });
}

fn drawer(ui: &mut Ui, app: &mut App) {
    let inner = Rect::from_min_size(ui.max_rect().min, vec2(270.0, ui.max_rect().height())).shrink(10.0);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    ui.label(egui::RichText::new("Up next").size(15.0).strong());
    playlist(&mut ui, app);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        self.tick(ctx);
        keyboard(ctx, self);
        dropped_files(ctx, self);
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.swallow_click = false;
        }

        // In full screen the bar stays hidden until the mouse moves at the bottom edge,
        // and the pointer disappears once it has been still for a moment.
        let screen = ctx.screen_rect();
        if ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_down()) {
            self.mouse_moved = Instant::now();
        }
        let in_use = self.dialog != Dialog::None || self.menu.open || ctx.is_context_menu_open() || ctx.memory(|m| m.any_popup_open());
        let idle = self.fullscreen && !in_use && self.mouse_moved.elapsed() > Duration::from_secs(2);
        let near_bottom = ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| p.y > screen.bottom() - 130.0));
        let pal = theme::palette(self.settings.dark);
        let bar_frame = egui::Frame::new().fill(pal.panel).inner_margin(egui::Margin { left: 14, right: 14, top: 6, bottom: 6 });
        let mut bar_height = 0.0;
        let mut top_height = 0.0;

        if !self.fullscreen {
            let frame = egui::Frame::new().fill(pal.panel);
            egui::TopBottomPanel::top("title").exact_height(TITLE).frame(frame).show_separator_line(false)
                .show(ctx, |ui| title_bar(ui, self, pal));
            top_height = TITLE;
            if self.settings.classic_menu {
                let menu = egui::TopBottomPanel::top("menu").show(ctx, |ui| {
                    egui::menu::bar(ui, |ui| all_menus(ui, self));
                });
                top_height += menu.response.rect.height();
            }
            let video_page = !self.on_home() && self.record_page.is_none() && (self.footage.is_none() || self.footage_hidden);
            if (self.settings.show_bar && video_page) || (self.recording.is_some() && self.record_page.is_none()) {
                let bar = egui::TopBottomPanel::bottom("bar").frame(bar_frame).show_separator_line(false)
                    .show(ctx, |ui| bottom_bar(ui, self, pal));
                bar_height = bar.response.rect.height();
            }
            if self.settings.statistics {
                egui::TopBottomPanel::bottom("statistics").show(ctx, |ui| statistics(ui, self));
            }
            if self.settings.information {
                egui::TopBottomPanel::bottom("information").show(ctx, |ui| information(ui, self));
            }
        }
        // In full screen the drawer is part of the floating controls, above the bar.
        let open = ctx.animate_bool_with_time(egui::Id::new("playlist-open"), self.settings.playlist, 0.25);
        let width = 270.0 * (1.0 - (1.0 - open).powi(3));
        if open > 0.0 && !self.fullscreen {
            egui::SidePanel::right("playlist").resizable(false).exact_width(width).frame(egui::Frame::new().fill(pal.panel))
                .show_separator_line(false)
                .show(ctx, |ui| drawer(ui, self));
        }
        let menu_page = self.on_home() || self.record_page.is_some() || (self.footage.is_some() && !self.footage_hidden);
        if !self.fullscreen && menu_page && screen.width() < NAV_IN_TITLE {
            egui::TopBottomPanel::top("nav").exact_height(46.0).frame(egui::Frame::new().fill(pal.panel)).show_separator_line(false)
                .show(ctx, |ui| nav_bar(ui, self, pal, ui.max_rect().center()));
            top_height += 46.0;
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::BLACK)).show(ctx, |ui| {
            if !self.fullscreen {
                self.chrome = screen.size() - ui.available_size();
            }
            if self.record_page.is_some() {
                self.home.left();
                crate::recorder_page::show(ui, self, pal);
            } else if self.footage.is_some() && !self.footage_hidden {
                self.home.left();
                crate::footage::show(ui, self, pal);
            } else if self.on_home() {
                crate::home::show(ui, self, pal);
            } else {
                self.home.left();
                video_area(ui, self);
            }
        });
        // Full screen: the bar floats over the picture, so the picture does not jump.
        if self.fullscreen && ((near_bottom && !idle) || self.menu.open) {
            let bar = egui::Area::new(egui::Id::new("floating-bar")).anchor(Align2::CENTER_BOTTOM, [0.0, 0.0]).show(ctx, |ui| {
                bar_frame.show(ui, |ui| {
                    ui.set_width(screen.width() - 28.0);
                    bottom_bar(ui, self, pal);
                });
            });
            bar_height = bar.response.rect.height();
        }
        if self.fullscreen && self.settings.playlist && open > 0.0 {
            egui::Area::new(egui::Id::new("floating-playlist")).anchor(Align2::RIGHT_TOP, [270.0 - width, 0.0]).show(ctx, |ui| {
                egui::Frame::new().fill(pal.panel).show(ui, |ui| {
                    let size = vec2(270.0, (screen.height() - bar_height).max(100.0));
                    ui.set_min_size(size);
                    ui.set_max_size(size);
                    drawer(ui, self);
                });
            });
        }
        card_pill(ctx, self, pal, top_height);
        ask_install(ctx, self, pal);
        ask_default(ctx, self, pal);
        toast(ctx, self, top_height);
        // closing the window must not cut a copy in half
        if ctx.input(|i| i.viewport().close_requested()) && self.footage.as_ref().is_some_and(|f| f.copying()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.footage_hidden = false;
            self.say("Still copying. Press Stop first, then close.");
        }
        let was_open = self.menu.open;
        let area = crate::more::show(ctx, self, bar_height);
        // A click anywhere else closes the More menu.
        if was_open && self.menu.open {
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| !area.is_some_and(|a| a.contains(p)) && !self.more_button.contains(p))
            });
            if outside && !ctx.memory(|m| m.any_popup_open()) {
                self.menu.open = false;
                self.swallow_click = true;
            }
        }
        dialogs(ctx, self);
        if !self.fullscreen && !MAC {
            resize_edges(ctx);
        }
        if idle {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }

        // Video frames wake us by themselves; this keeps the clock and messages moving.
        ctx.request_repaint_after(Duration::from_millis(if self.status.loaded { 200 } else { 500 }));
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.shutdown(gl);
    }
}
