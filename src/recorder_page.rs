//! The Record page: see what will be recorded, set it up, record, and find the results.

use crate::app::{file_name, format_time, App};
use crate::clipinfo::{self, THUMB};
use crate::home::recordings;
use crate::import::{size, Item};
use crate::record::{self, Meter, Preview, Source, VIEW};
use crate::theme::{self, Palette};
use crate::widgets;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

type Loaded = (PathBuf, Option<Vec<u8>>, f64);

pub struct RecordPage {
    tab: Source,
    preview: Option<Preview>,
    view: Option<egui::TextureHandle>,
    meter: Option<Meter>,
    countdown: Option<Instant>,
    /// waiting for the recording process to show up
    starting: Option<Instant>,
    files: Vec<PathBuf>,
    listed: Instant,
    about: HashMap<PathBuf, (Option<egui::TextureHandle>, f64)>,
    worker: (Sender<PathBuf>, Receiver<Loaded>),
    rename: Option<(PathBuf, String)>,
    delete: Option<PathBuf>,
}

fn worker(ctx: egui::Context) -> (Sender<PathBuf>, Receiver<Loaded>) {
    let (ask, wanted) = channel::<PathBuf>();
    let (send, done) = channel();
    std::thread::spawn(move || {
        for path in wanted {
            let item = Item { path: path.clone(), rel: PathBuf::new(), size: 0, mtime: 0, video: true, owner: None };
            let seconds = clipinfo::read(&item, None).seconds;
            if send.send((path.clone(), clipinfo::thumbnail(&path), seconds)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (ask, done)
}

impl RecordPage {
    pub fn new(tab: Source, ctx: &egui::Context) -> Self {
        RecordPage {
            tab,
            preview: None,
            view: None,
            meter: None,
            countdown: None,
            starting: None,
            files: recordings(),
            listed: Instant::now(),
            about: HashMap::new(),
            worker: worker(ctx.clone()),
            rename: None,
            delete: None,
        }
    }

    /// Escape: close what is open on the page first. Returns true to leave the page.
    pub fn escape(&mut self) -> bool {
        if self.countdown.take().is_some() || self.rename.take().is_some() || self.delete.take().is_some() {
            return false;
        }
        true
    }

    fn switch(&mut self, tab: Source) {
        if self.tab != tab {
            self.tab = tab;
            self.preview = None;
            self.view = None;
        }
    }
}

/// Rename without ever writing over another file, keeping the ending.
fn rename(file: &Path, name: &str) -> Result<PathBuf, String> {
    let name = crate::import::clean(name);
    if name.is_empty() {
        return Err("Type a name first".into());
    }
    let ending = file.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let name = name.strip_suffix(&ending).unwrap_or(&name);
    let target = file.with_file_name(format!("{name}{ending}"));
    if target == file {
        return Ok(target);
    }
    // a hard link fails if the name is taken, so nothing is ever overwritten
    std::fs::hard_link(file, &target).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists { "That name is already used".into() } else { e.to_string() }
    })?;
    std::fs::remove_file(file).map_err(|e| e.to_string())?;
    Ok(target)
}

fn follow_rename(app: &mut App, old: &str, new: &str) {
    let swap = |f: &mut String| {
        if f == old {
            *f = new.to_string();
        }
    };
    app.settings.recent.iter_mut().for_each(swap);
    app.settings.favorites.iter_mut().for_each(swap);
    app.settings.positions.iter_mut().for_each(|p| swap(&mut p.0));
    app.settings.save();
}

fn card(pal: Palette) -> egui::Frame {
    egui::Frame::new().fill(pal.panel).stroke(Stroke::new(1.0, pal.line)).corner_radius(16.0).inner_margin(12.0)
}

/// Three choices in one rounded bar.
fn choices<T: PartialEq + Copy>(ui: &mut Ui, pal: Palette, width: f32, value: T, options: [(T, &str); 3]) -> Option<T> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    ui.painter().rect_filled(rect, 17.0, pal.hover);
    let mut picked = None;
    for (i, (option, label)) in options.into_iter().enumerate() {
        let area = Rect::from_min_size(rect.min + vec2(3.0 + i as f32 * (width - 6.0) / 3.0, 3.0), vec2((width - 6.0) / 3.0, 28.0));
        let response = ui.interact(area, ui.id().with(("choice", label)), Sense::click());
        if option == value {
            ui.painter().rect_filled(area, 14.0, pal.accent);
        }
        let colour = if option == value { pal.on_accent } else if response.hovered() { pal.accent } else { pal.ink };
        ui.painter().text(area.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.5), colour);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        if response.clicked() {
            picked = Some(option);
        }
    }
    picked
}

fn meter_bar(ui: &mut Ui, pal: Palette, level: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    // quiet sounds should still move it: show the level on a decibel scale
    let shown = if level <= 0.0 { 0.0 } else { (1.0 + 20.0 * level.log10() / 45.0).clamp(0.0, 1.0) };
    let step = rect.width() / 16.0;
    for i in 0..16 {
        let lit = (i as f32 + 0.5) / 16.0 <= shown;
        let colour = match (lit, i) {
            (false, _) => pal.line,
            (true, 15) => theme::RED,
            (true, 12..) => Color32::from_rgb(0xe8, 0xa3, 0x3d),
            (true, _) => Color32::from_rgb(0x4c, 0xaf, 0x6d),
        };
        let part = Rect::from_min_size(rect.min + vec2(i as f32 * step, 0.0), vec2(step - 3.0, 9.0));
        ui.painter().rect_filled(part, 2.0, colour);
    }
}

fn settings_column(ui: &mut Ui, app: &mut App, page: &mut RecordPage, pal: Palette, busy: bool) {
    let mut changed = false;
    card(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new("Sound").color(pal.soft));
        ui.add_enabled_ui(!busy, |ui| {
            changed |= widgets::switch(ui, pal, &mut app.settings.record_microphone, "Microphone").changed();
            if let Some(meter) = &page.meter {
                meter_bar(ui, pal, meter.level());
                ui.label(egui::RichText::new("Speak: it should not reach the red end.").size(11.5).color(pal.soft));
            }
            changed |= widgets::switch(ui, pal, &mut app.settings.record_computer, "Computer sound").changed();
        });
    });
    card(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new("Quality").color(pal.soft));
        ui.add_enabled_ui(!busy, |ui| {
            let width = ui.available_width();
            if let Some(q) = choices(ui, pal, width, app.settings.record_quality, [(0, "Small"), (1, "Good"), (2, "Best")]) {
                app.settings.record_quality = q;
                changed = true;
            }
        });
    });
    if changed {
        app.settings.save();
    }
}

enum Act {
    Play(PathBuf),
    Folder(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
}

fn file_row(ui: &mut Ui, pal: Palette, page: &RecordPage, file: &Path, act: &mut Option<Act>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 10.0, pal.hover);
    }
    let thumb = Rect::from_min_size(rect.min + vec2(4.0, 6.0), vec2(60.0, 34.0));
    ui.painter().rect_filled(thumb, 6.0, pal.hover);
    let about = page.about.get(file);
    if let Some(texture) = about.and_then(|a| a.0.as_ref()) {
        egui::Image::new(texture).corner_radius(6.0).paint_at(ui, thumb);
    }
    let text = ui.painter().with_clip_rect(Rect::from_min_max(pos2(thumb.right(), rect.top()), pos2(rect.right() - 34.0, rect.bottom())));
    let name = short_name(&file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    text.text(pos2(thumb.right() + 9.0, rect.center().y - 1.0), Align2::LEFT_BOTTOM, name, FontId::proportional(13.0), pal.ink);
    let bytes = std::fs::metadata(file).map_or(0, |m| m.len());
    let seconds = about.map_or(0.0, |a| a.1);
    text.text(pos2(thumb.right() + 9.0, rect.center().y + 2.0), Align2::LEFT_TOP, format!("{}  ·  {}", format_time(seconds), size(bytes)),
        FontId::proportional(11.5), pal.soft);
    let dots = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(30.0, 30.0));
    let more = ui.interact(dots, response.id.with("more"), Sense::click()).on_hover_text("More");
    for x in [-6.0, 0.0, 6.0] {
        ui.painter().circle_filled(dots.center() + vec2(x, 0.0), 2.0, if more.hovered() { pal.accent } else { pal.soft });
    }
    let id = response.id.with("menu");
    if more.clicked() || response.secondary_clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    egui::popup_below_widget(ui, id, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_width(160.0);
        for (label, make) in [
            ("Play", Act::Play as fn(PathBuf) -> Act),
            ("Show in folder", Act::Folder),
            ("Rename", Act::Rename),
            ("Delete", Act::Delete),
        ] {
            if ui.add(egui::Button::new(label).min_size(vec2(160.0, 30.0))).clicked() {
                *act = Some(make(file.to_path_buf()));
            }
        }
    });
    if response.clicked() {
        *act = Some(Act::Play(file.to_path_buf()));
    }
}

/// "Screen 2026-12-30 02.13.55" is too long for the list: "Screen 30/12 02.13".
fn short_name(name: &str) -> String {
    let parts: Vec<&str> = name.split(' ').collect();
    if let [kind, date, time] = parts[..] {
        let day: Vec<&str> = date.split('-').collect();
        if day.len() == 3 && day[0].len() == 4 && time.len() == 8 && time.is_ascii() {
            return format!("{kind} {}/{} {}", day[2], day[1], &time[..5]);
        }
    }
    name.to_string()
}

/// Ask before anything happens to a file.
fn questions(ctx: &egui::Context, app: &mut App, page: &mut RecordPage, pal: Palette) {
    let window = |title: &str| {
        egui::Window::new(title.to_string()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0])
    };
    let mut close = false;
    if let Some((file, name)) = &mut page.rename {
        window("Rename").show(ctx, |ui| {
            let field = ui.add(egui::TextEdit::singleline(name).desired_width(320.0).margin(vec2(10.0, 6.0)));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !enter {
                field.request_focus();
            }
            ui.horizontal(|ui| {
                if widgets::primary(ui, pal, "Rename").clicked() || enter {
                    match rename(file, name) {
                        Ok(new) => {
                            follow_rename(app, &file.to_string_lossy(), &new.to_string_lossy());
                            close = true;
                        }
                        Err(why) => app.say(why),
                    }
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    }
    if close {
        page.rename = None;
        page.files = recordings();
        close = false;
    }
    if let Some(file) = &page.delete {
        window("Move to the Trash?").show(ctx, |ui| {
            ui.label(file_name(&file.to_string_lossy()));
            ui.label(egui::RichText::new("You can take it back out of the Trash.").color(pal.soft));
            ui.horizontal(|ui| {
                if widgets::primary(ui, pal, "Move to Trash").clicked() {
                    let done = std::process::Command::new("gio").arg("trash").arg(file).status().is_ok_and(|s| s.success());
                    if done {
                        app.settings.forget_recent(&file.to_string_lossy());
                        app.settings.favorites.retain(|f| f != &*file.to_string_lossy());
                        app.settings.save();
                    } else {
                        app.say("Could not move it to the Trash");
                    }
                    close = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    }
    if close {
        page.delete = None;
        page.files = recordings();
    }
}

pub fn show(ui: &mut Ui, app: &mut App, pal: Palette) {
    let ctx = ui.ctx().clone();
    let Some(mut page) = app.record_page.take() else { return };
    let active = app.recording.clone();
    if active.is_some() {
        page.starting = None;
    }
    // Give up waiting if the recording never appeared; the message says why.
    if page.starting.is_some_and(|t| t.elapsed() > Duration::from_secs(4)) {
        page.starting = None;
    }
    if let Some(a) = &active {
        page.switch(a.source);
    }

    // thumbnails and the list of finished recordings
    while let Ok((path, pixels, seconds)) = page.worker.1.try_recv() {
        let texture = pixels.map(|p| {
            ctx.load_texture(path.to_string_lossy(), egui::ColorImage::from_rgba_unmultiplied(THUMB, &p), egui::TextureOptions::LINEAR)
        });
        page.about.insert(path, (texture, seconds));
    }
    if page.listed.elapsed() > Duration::from_secs(2) {
        page.files = recordings();
        page.listed = Instant::now();
    }
    if let Some(a) = &active {
        page.files.retain(|f| *f != a.file);
    }
    for file in page.files.iter().take(30) {
        // a file still being written is read once it is finished
        if active.is_none() && !page.about.contains_key(file) {
            page.about.insert(file.clone(), (None, 0.0));
            let _ = page.worker.0.send(file.clone());
        }
    }

    // the live picture: camera or screen, only while this page is open
    let waiting = page.starting.is_some() || active.is_some();
    if waiting || page.tab == Source::Sound {
        page.preview = None;
    } else if page.preview.as_ref().is_none_or(|p| p.source != page.tab) && page.countdown.is_none() {
        page.preview = Preview::start(page.tab);
    }
    match (app.settings.record_microphone, page.meter.is_some()) {
        (true, false) => page.meter = Meter::start(),
        (false, true) => page.meter = None,
        _ => {}
    }
    if let Ok(pixels) = std::fs::read(record::view_file()) {
        if pixels.len() == VIEW[0] * VIEW[1] * 4 {
            let image = egui::ColorImage::from_rgba_unmultiplied(VIEW, &pixels);
            page.view = Some(ctx.load_texture("live", image, egui::TextureOptions::LINEAR));
        }
    }

    // count down, then free the camera and start
    let count = page.countdown.map(|t| 3 - t.elapsed().as_secs() as i64);
    if count.is_some_and(|c| c <= 0) {
        page.countdown = None;
        page.preview = None;
        match record::start(page.tab) {
            Ok(()) => {
                page.starting = Some(Instant::now());
                page.view = None;
                // out of its own picture, when there is another way to stop
                if page.tab == Source::Screen && (app.settings.record_icon || !app.settings.record_hotkey.is_empty()) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            }
            Err(why) => app.say(why),
        }
    }

    let area = ui.max_rect();
    ui.painter().rect_filled(area, 0.0, pal.panel);
    let inner = area.shrink2(vec2(16.0, 10.0));
    let side = 270.0_f32.min(inner.width() * 0.45);
    let left = Rect::from_min_max(inner.min, pos2(inner.right() - side - 14.0, inner.bottom()));
    let right = Rect::from_min_max(pos2(left.right() + 14.0, inner.top()), inner.max);

    // the big picture and the record button
    let tabs = Rect::from_min_size(pos2(left.center().x - 165.0_f32.min(left.width() / 2.0), left.top()), vec2(330.0_f32.min(left.width()), 34.0));
    let mut top = ui.new_child(egui::UiBuilder::new().max_rect(tabs));
    top.add_enabled_ui(!waiting && page.countdown.is_none(), |ui| {
        let options = [(Source::Screen, "Screen"), (Source::Camera, "Camera"), (Source::Sound, "Sound only")];
        if let Some(tab) = choices(ui, pal, tabs.width(), page.tab, options) {
            page.switch(tab);
        }
    });
    let stage = Rect::from_min_max(pos2(left.left(), left.top() + 44.0), pos2(left.right(), left.bottom() - 74.0));
    ui.painter().rect_filled(stage, 16.0, Color32::from_rgb(0x10, 0x13, 0x18));
    let recording_screen = active.as_ref().is_some_and(|a| a.source == Source::Screen);
    let message = |ui: &Ui, text: &str| {
        ui.painter().text(stage.center(), Align2::CENTER_CENTER, text, FontId::proportional(15.0), Color32::from_gray(210));
    };
    if page.tab == Source::Sound {
        message(ui, "Sound only: nothing to see, just press record");
    } else if recording_screen {
        message(ui, "Recording the whole screen");
    } else if let Some(view) = &page.view {
        let fit = (stage.width() / VIEW[0] as f32).min(stage.height() / VIEW[1] as f32);
        let picture = Rect::from_center_size(stage.center(), vec2(VIEW[0] as f32, VIEW[1] as f32) * fit);
        egui::Image::new(view).corner_radius(16.0).paint_at(ui, picture);
    } else {
        message(ui, "Getting the picture ready...");
    }
    let (label, fill) = if active.is_some() {
        ("Recording", theme::RED)
    } else {
        ("Preview · nothing is recorded yet", Color32::from_black_alpha(170))
    };
    if page.tab != Source::Sound || active.is_some() {
        let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(12.0), Color32::WHITE);
        let tag = Rect::from_min_size(stage.min + vec2(12.0, 12.0), galley.size() + vec2(22.0, 10.0));
        ui.painter().rect_filled(tag, 13.0, fill);
        ui.painter().galley(tag.min + vec2(11.0, 5.0), galley, Color32::WHITE);
    }
    if let Some(c) = count.filter(|c| *c > 0) {
        ui.painter().circle_filled(stage.center(), 58.0, Color32::from_black_alpha(190));
        ui.painter().text(stage.center(), Align2::CENTER_CENTER, c.to_string(), FontId::proportional(64.0), Color32::WHITE);
    }

    let bar = Rect::from_min_max(pos2(left.left(), stage.bottom() + 8.0), left.max);
    let centre = pos2(bar.center().x, bar.center().y);
    let button = Rect::from_center_size(centre, vec2(62.0, 62.0));
    let response = ui.interact(button, egui::Id::new("record-button"), Sense::click());
    let stopping = active.is_some();
    ui.painter().circle_stroke(centre, 29.0, Stroke::new(4.0, if response.hovered() { pal.accent } else { pal.line }));
    if stopping {
        ui.painter().rect_filled(Rect::from_center_size(centre, vec2(24.0, 24.0)), 6.0, theme::RED);
    } else {
        ui.painter().circle_filled(centre, if response.is_pointer_button_down_on() { 18.0 } else { 21.0 }, theme::RED);
    }
    let seconds = active.as_ref().map_or(0.0, |a| a.seconds());
    ui.painter().text(pos2(centre.x - 56.0, centre.y), Align2::RIGHT_CENTER, format_time(seconds), FontId::proportional(22.0), pal.ink);
    let hint = if stopping { "Press to stop\nand save" } else if count.is_some() { "Press Esc\nto cancel" } else { "Press to record" };
    ui.painter().text(pos2(centre.x + 48.0, centre.y), Align2::LEFT_CENTER, hint, FontId::proportional(12.0), pal.soft);
    let response = response.on_hover_text(if stopping { "Stop and save" } else { "Record" });
    if response.clicked() {
        if stopping {
            record::stop();
        } else if page.countdown.is_none() && page.starting.is_none() {
            let sounds = record::Sounds { microphone: app.settings.record_microphone, computer: app.settings.record_computer };
            match record::refuse(page.tab, sounds) {
                Some(why) => app.say(why),
                None => page.countdown = Some(Instant::now()),
            }
        }
    }

    // settings, then the recordings
    let mut act = None;
    let mut column = ui.new_child(egui::UiBuilder::new().max_rect(right));
    egui::ScrollArea::vertical().id_salt("record-side").auto_shrink(false).show(&mut column, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let busy = waiting || page.countdown.is_some();
        settings_column(ui, app, &mut page, pal, busy);
        card(pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Your recordings").color(pal.soft));
            if page.files.is_empty() {
                ui.label(egui::RichText::new("Nothing yet").color(pal.soft));
            }
            for file in page.files.iter().take(30) {
                file_row(ui, pal, &page, file, &mut act);
            }
        });
    });
    match act {
        Some(Act::Folder(file)) => crate::platform::show_in_folder(&file),
        Some(Act::Rename(file)) => {
            let name = file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            page.rename = Some((file, name));
        }
        Some(Act::Delete(file)) => page.delete = Some(file),
        Some(Act::Play(file)) => {
            // leaving the page releases the camera and microphone
            app.open(vec![file.to_string_lossy().into_owned()]);
            return;
        }
        None => {}
    }
    questions(&ctx, app, &mut page, pal);
    ctx.request_repaint_after(Duration::from_millis(100));
    app.record_page = Some(page);
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_names_are_shortened() {
        assert_eq!(super::short_name("Screen 2026-12-30 02.13.55"), "Screen 30/12 02.13");
        assert_eq!(super::short_name("my clip"), "my clip");
    }

    #[test]
    fn renaming_keeps_the_ending_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("lightplay-rename-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.mp4"), "one").unwrap();
        std::fs::write(dir.join("b.mp4"), "two").unwrap();
        assert!(super::rename(&dir.join("a.mp4"), "b").is_err());
        assert_eq!(std::fs::read(dir.join("b.mp4")).unwrap(), b"two");
        assert_eq!(super::rename(&dir.join("a.mp4"), "my clip.mp4").unwrap(), dir.join("my clip.mp4"));
        assert!(!dir.join("a.mp4").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
