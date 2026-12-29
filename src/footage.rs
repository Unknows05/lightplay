//! The card footage page: see the clips, pick some, then copy the whole card.

use crate::app::{format_time, App};
use crate::awake::Awake;
use crate::card::Card;
use crate::clipinfo::{self, Info, THUMB};
use crate::import::{self, clean, folder_name, size, Item, Job, Memory, Progress, Report};
use crate::panel;
use crate::theme::{self, Palette};
use crate::widgets::{self, Icon};
use eframe::egui::{self, vec2, Align2, Color32, Rect, Sense, Stroke, Ui};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

enum News {
    Files(Vec<Item>, Vec<String>),
    Info(usize, Info, bool, Option<String>),
    Thumb(usize, Vec<u8>),
}

struct Clip {
    item: usize,
    info: Option<Info>,
    before: bool,
    /// kept so copying does not have to read the card again on the window's thread
    print: Option<String>,
    thumb: Option<egui::TextureHandle>,
    selected: bool,
}

struct Form {
    /// date as found on the clips -> date the owner wants
    dates: BTreeMap<String, String>,
    project: String,
    camera: String,
    again: bool,
    /// copy photos and other files too
    all: bool,
    problem: Option<String>,
}

struct Copying {
    progress: Arc<Progress>,
    done: Receiver<Report>,
    total_bytes: u64,
    total_files: usize,
    folders: Vec<PathBuf>,
    left: (usize, usize),
    _awake: Awake,
}

pub struct Footage {
    pub card: Card,
    items: Arc<Vec<Item>>,
    clips: Vec<Clip>,
    problems: Vec<String>,
    news: Receiver<News>,
    scanned: bool,
    destination: Option<Receiver<Option<PathBuf>>>,
    form: Option<Form>,
    copying: Option<Copying>,
    /// report, folders, and (photos, other files) left on the card
    result: Option<(Report, Vec<PathBuf>, (usize, usize))>,
    /// the card was pulled out: close as soon as nothing is showing
    pub gone: bool,
}

/// Sony cameras keep a small picture of each clip, far quicker to read than the clip.
fn preview_of(clip: &std::path::Path) -> Option<PathBuf> {
    let name = format!("{}T01.JPG", clip.file_stem()?.to_string_lossy());
    Some(clip.parent()?.parent()?.join("THMBNL").join(name)).filter(|p| p.is_file())
}

/// List the card, then read every clip on two quiet background threads.
fn load(card: PathBuf, ctx: egui::Context) -> Receiver<News> {
    let (send, news) = channel();
    std::thread::spawn(move || {
        let (items, problems) = import::scan(&card);
        let items = Arc::new(items);
        if send.send(News::Files(items.to_vec(), problems)).is_err() {
            return;
        }
        ctx.request_repaint();
        let videos: Vec<usize> = (0..items.len()).filter(|&i| items[i].video).collect();
        // two rounds: the dates first, so copying can start, then the pictures
        let queue = Arc::new(Mutex::new(videos.clone().into_iter()));
        let pictures = Arc::new(Mutex::new(videos.into_iter()));
        for _ in 0..2 {
            let (items, queue, pictures, send, ctx) = (items.clone(), queue.clone(), pictures.clone(), send.clone(), ctx.clone());
            std::thread::spawn(move || {
                let memory = Memory::load(Memory::default_file());
                loop {
                    let Some(n) = queue.lock().unwrap().next() else { break };
                    let sidecar = items.iter().find(|i| i.owner == Some(n) && i.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")));
                    let info = clipinfo::read(&items[n], sidecar.map(|i| i.path.as_path()));
                    let print = import::fingerprint(&items[n]).ok();
                    let before = print.as_deref().is_some_and(|p| memory.has(p));
                    // the page was closed: stop reading the card
                    if send.send(News::Info(n, info, before, print)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
                loop {
                    let Some(n) = pictures.lock().unwrap().next() else { break };
                    let path = preview_of(&items[n].path).unwrap_or_else(|| items[n].path.clone());
                    if let Some(pixels) = clipinfo::thumbnail(&path) {
                        if send.send(News::Thumb(n, pixels)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
            });
        }
    });
    news
}

impl Footage {
    pub fn new(card: Card, ctx: &egui::Context) -> Self {
        let news = load(card.root.clone(), ctx.clone());
        Footage {
            card,
            items: Arc::default(),
            clips: Vec::new(),
            problems: Vec::new(),
            news,
            scanned: false,
            destination: None,
            form: None,
            copying: None,
            result: None,
            gone: false,
        }
    }

    pub fn copying(&self) -> bool {
        self.copying.is_some()
    }

    /// Something on screen that must not vanish when the card is pulled out.
    pub fn busy(&self) -> bool {
        self.copying.is_some() || self.result.is_some()
    }

    /// Escape: close the folder box first, then the page. Returns true to close the page.
    pub fn escape(&mut self) -> bool {
        if self.busy() {
            false
        } else if self.form.is_some() {
            self.form = None;
            false
        } else {
            true
        }
    }

    pub fn stop(&self) {
        if let Some(c) = &self.copying {
            c.progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Ask the copy to stop and wait, so no half-written file is left behind.
    pub fn stop_and_wait(&mut self) {
        self.stop();
        if let Some(c) = self.copying.take() {
            let _ = c.done.recv();
        }
    }

    fn take_news(&mut self, ctx: &egui::Context) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Files(items, problems) => {
                    self.clips = (0..items.len())
                        .filter(|&i| items[i].video)
                        .map(|item| Clip { item, info: None, before: false, print: None, thumb: None, selected: false })
                        .collect();
                    self.items = Arc::new(items);
                    self.problems = problems;
                    self.scanned = true;
                }
                News::Info(n, info, before, print) => {
                    if let Some(c) = self.clips.iter_mut().find(|c| c.item == n) {
                        c.info = Some(info);
                        c.before = before;
                        c.print = print;
                    }
                }
                News::Thumb(n, pixels) => {
                    if let Some(c) = self.clips.iter_mut().find(|c| c.item == n) {
                        let image = egui::ColorImage::from_rgba_unmultiplied(THUMB, &pixels);
                        c.thumb = Some(ctx.load_texture(format!("clip{n}"), image, egui::TextureOptions::LINEAR));
                    }
                }
            }
        }
    }

    fn reading(&self) -> bool {
        !self.scanned || self.clips.iter().any(|c| c.info.is_none())
    }

    /// The day an item belongs to.
    fn day(&self, n: usize) -> String {
        let owner = self.items[n].owner.unwrap_or(n);
        // the camera's own bookkeeping files follow the first video, not their own date
        let media = self.items[owner].path.extension().is_some_and(|e| {
            ["jpg", "jpeg", "heic", "png", "arw", "cr2", "cr3", "nef", "dng", "raf", "gpr", "wav", "mp3", "m4a"]
                .iter().any(|m| e.eq_ignore_ascii_case(m))
        });
        let owner = match self.clips.first() {
            Some(first) if !self.items[owner].video && !media => first.item,
            _ => owner,
        };
        self.clips
            .iter()
            .find(|c| c.item == owner)
            .and_then(|c| c.info.as_ref())
            .map_or_else(|| clipinfo::local(self.items[n].mtime).0, |i| i.date.clone())
    }

    fn dates(&self, all: bool) -> BTreeMap<String, String> {
        (0..self.items.len()).filter(|&n| import::wanted(&self.items[n], all)).map(|n| (self.day(n), self.day(n))).collect()
    }

    /// (photos, other files) that will stay on the card.
    fn left_behind(&self, all: bool) -> (usize, usize) {
        let left = self.items.iter().filter(|i| !import::wanted(i, all));
        let photos = left.clone().filter(|i| import::is_photo(i)).count();
        (photos, left.count() - photos)
    }

    fn new_form(&self, last_camera: &str) -> Form {
        let dates = self.dates(false);
        let found = self.clips.iter().filter_map(|c| c.info.as_ref()).map(|i| i.camera.clone()).find(|c| !c.is_empty());
        Form {
            dates,
            project: String::new(),
            camera: found.unwrap_or_else(|| last_camera.to_string()),
            again: false,
            all: false,
            problem: None,
        }
    }

    fn jobs(&self, form: &Form, destination: &std::path::Path) -> (Vec<Job>, Vec<PathBuf>) {
        let sorted = self.clips.iter().any(|c| c.selected);
        let mut folders = Vec::new();
        let jobs = (0..self.items.len())
            .filter(|&n| import::wanted(&self.items[n], form.all))
            .map(|n| {
                let item = self.items[n].clone();
                let day = self.day(n);
                let date = chosen(&day, form.dates.get(&day).map_or("", String::as_str));
                let folder = destination.join(folder_name(date, &form.project, &form.camera));
                if !folders.contains(&folder) {
                    folders.push(folder.clone());
                }
                let owner = item.owner.unwrap_or(n);
                let group = match self.clips.iter().find(|c| c.item == owner) {
                    Some(c) if sorted => PathBuf::from(if c.selected { "Selected" } else { "Not selected" }),
                    Some(_) => PathBuf::new(),
                    None => PathBuf::from("Other files").join(item.rel.parent().unwrap_or(std::path::Path::new(""))),
                };
                Job { item, folder, sub: group }
            })
            .collect();
        (jobs, folders)
    }

    fn start_copy(&mut self, ctx: &egui::Context, destination: PathBuf) {
        let Some(form) = &self.form else { return };
        let (jobs, folders) = self.jobs(form, &destination);
        let again = form.again;
        let left = self.left_behind(form.all);
        let total: u64 = jobs.iter().map(|j| j.item.size).sum();
        let biggest = jobs.iter().map(|j| j.item.size).max().unwrap_or(0);
        let Some(lock) = import::lock(&Memory::default_file().with_extension("lock")) else {
            if let Some(form) = &mut self.form {
                form.problem = Some("Already copying in another window".into());
            }
            return;
        };
        // room is only needed for what will really be copied
        let mut memory = Memory::load(Memory::default_file());
        let needed: u64 = jobs
            .iter()
            .filter(|j| {
                let print = self.clips.iter().find(|c| self.items[c.item].path == j.item.path).and_then(|c| c.print.as_deref());
                again || !print.is_some_and(|p| memory.has(p))
            })
            .map(|j| j.item.size)
            .sum();
        let problem = import::refuse(&self.card.root, &destination, biggest, needed);
        if let Some(form) = &mut self.form {
            form.problem = problem.clone();
        }
        if problem.is_some() {
            return;
        }
        let progress = Arc::new(Progress::default());
        let (send, done) = channel();
        let (card, shared, ctx2) = (self.card.root.clone(), progress.clone(), ctx.clone());
        let total_files = jobs.len();
        let listed = self.items.clone();
        std::thread::spawn(move || {
            let _lock = lock;
            let _ = send.send(import::run(&card, &listed, &jobs, &mut memory, again, &shared));
            ctx2.request_repaint();
        });
        let mut awake = Awake::for_copying();
        awake.set(true);
        self.copying = Some(Copying { progress, done, total_bytes: total, total_files, folders, left, _awake: awake });
        self.form = None;
    }
}

enum Act {
    Close,
    Play(PathBuf),
    OpenForm,
    Choose,
    Start,
}

const TILE: f32 = 176.0;

fn tile(ui: &mut Ui, pal: Palette, clip: &mut Clip, item: &Item, act: &mut Option<Act>) {
    let width = 208.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, TILE), Sense::hover());
    let picture = Rect::from_min_size(rect.min, vec2(width, width * 9.0 / 16.0));
    let response = ui.interact(picture, ui.id().with(clip.item), Sense::click()).on_hover_text("Play");
    let painter = ui.painter();
    painter.rect_filled(picture, 10.0, pal.hover);
    if let Some(texture) = &clip.thumb {
        egui::Image::new(texture).corner_radius(10.0).paint_at(ui, picture);
    } else {
        widgets::icon(painter, Icon::Play, picture.center(), 1.4, pal.soft);
    }
    let painter = ui.painter();
    if clip.selected {
        painter.rect_stroke(picture, 10.0, Stroke::new(3.0, pal.accent), egui::StrokeKind::Inside);
    }
    response.context_menu(|ui| crate::ui::folder_item(ui, &item.path.to_string_lossy()));
    if response.clicked() {
        *act = Some(Act::Play(item.path.clone()));
    }
    let mark = egui::pos2(picture.right() - 18.0, picture.top() + 18.0);
    let select = ui.interact(Rect::from_center_size(mark, vec2(30.0, 30.0)), ui.id().with(("select", clip.item)), Sense::click())
        .on_hover_text("Select");
    let painter = ui.painter();
    painter.circle(mark, 11.0, if clip.selected { pal.accent } else { Color32::from_black_alpha(120) }, Stroke::new(1.5, Color32::WHITE));
    if clip.selected {
        widgets::icon(painter, Icon::Check, mark, 0.6, pal.on_accent);
    }
    if select.clicked() {
        clip.selected ^= true;
    }
    let name = item.path.file_name().unwrap_or_default().to_string_lossy();
    let small = egui::FontId::proportional(12.0);
    let line = |y: f32, text: String, color| {
        painter.with_clip_rect(rect.intersect(painter.clip_rect()))
            .text(egui::pos2(rect.left() + 2.0, picture.bottom() + y), Align2::LEFT_CENTER, text, small.clone(), color);
    };
    let detail = clip.info.as_ref().map_or("Reading...".to_string(), |i| {
        format!("{}  {}  ·  {}  ·  {}", i.date, i.time, format_time(i.seconds), size(item.size))
    });
    line(13.0, name.into_owned(), pal.ink);
    line(30.0, detail, pal.soft);
    if clip.before {
        line(46.0, "Copied before".into(), pal.accent);
    }
}

fn primary(ui: &mut Ui, pal: Palette, text: &str, enabled: bool) -> bool {
    ui.add_enabled_ui(enabled, |ui| widgets::primary(ui, pal, text).clicked()).inner
}

fn grid(ui: &mut Ui, pal: Palette, f: &mut Footage, found: Option<&import::Summary>, act: &mut Option<Act>) {
    let chosen = f.clips.iter().filter(|c| c.selected).count();
    if panel::card(ui, pal, &f.card.name, found, Some("Close")) {
        *act = Some(Act::Close);
    }
    if !f.scanned {
        ui.label("Reading the card...");
        return;
    }
    let (photos, _) = f.left_behind(false);
    if photos > 0 {
        ui.label(egui::RichText::new(format!("Videos only: {photos} photos stay on the card.")).color(pal.soft));
    }
    ui.horizontal_wrapped(|ui| {
        let ready = !f.reading() && !f.clips.is_empty();
        if primary(ui, pal, "Copy videos...", ready) {
            *act = Some(Act::OpenForm);
        }
        if ui.button("Select all").clicked() {
            f.clips.iter_mut().for_each(|c| c.selected = true);
        }
        if ui.button("Select none").clicked() {
            f.clips.iter_mut().for_each(|c| c.selected = false);
        }
        let note = if f.reading() {
            "Reading the clips...".to_string()
        } else if chosen == 0 {
            "Tick clips to keep them in a \"Selected\" folder".to_string()
        } else {
            format!("{chosen} selected. The other videos are copied too.")
        };
        ui.label(egui::RichText::new(note).color(pal.soft));
    });
    for problem in &f.problems {
        ui.colored_label(theme::RED, problem);
    }
    ui.separator();
    let columns = ((ui.available_width() + 12.0) / 220.0).floor().max(1.0) as usize;
    let rows = f.clips.len().div_ceil(columns);
    let items = f.items.clone();
    // only the visible rows are drawn, so a card with thousands of clips stays quick
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, TILE, rows, |ui, visible| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for row in visible {
            ui.horizontal(|ui| {
                for clip in f.clips.iter_mut().skip(row * columns).take(columns) {
                    let item = &items[clip.item];
                    tile(ui, pal, clip, item, act);
                }
            });
        }
    });
}

const FIELD: egui::Vec2 = vec2(10.0, 6.0);

fn form_window(ctx: &egui::Context, f: &mut Footage, destination: &str, act: &mut Option<Act>, pal: Palette) {
    let Some(all) = f.form.as_ref().map(|form| form.all) else { return };
    let taken = f.items.iter().filter(|i| import::wanted(i, all));
    let (count, bytes) = (taken.clone().count(), taken.map(|i| i.size).sum::<u64>());
    let (left_photos, _) = f.left_behind(false);
    let mut toggled = false;
    let Some(form) = &mut f.form else { return };
    let mut open = true;
    egui::Window::new("New footage folder")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width(430.0);
            egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 130.0).show(ui, |ui| {
                egui::Grid::new("footage-form").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    for (found, wanted) in &mut form.dates {
                        ui.label("Date");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(wanted).desired_width(110.0).margin(FIELD));
                            let year: u32 = found.get(0..4).and_then(|y| y.parse().ok()).unwrap_or(0);
                            if year < 2015 || *found > clipinfo::local(now()).0 {
                                ui.colored_label(theme::RED, "Check the camera clock");
                            } else {
                                ui.label(egui::RichText::new("from the videos").color(pal.soft));
                            }
                        });
                        ui.end_row();
                    }
                    ui.label("Project");
                    ui.add(egui::TextEdit::singleline(&mut form.project).hint_text("[client name]").desired_width(260.0).margin(FIELD));
                    ui.end_row();
                    ui.label("Camera");
                    ui.add(egui::TextEdit::singleline(&mut form.camera).hint_text("Sony A7").desired_width(260.0).margin(FIELD));
                    ui.end_row();
                    ui.label("Save in");
                    ui.horizontal(|ui| {
                        if ui.button("Choose folder...").clicked() {
                            *act = Some(Act::Choose);
                        }
                        let shown = if destination.is_empty() { "not chosen yet" } else { destination };
                        ui.add(egui::Label::new(shown).truncate());
                    });
                    ui.end_row();
                });
                ui.add_space(6.0);
                for (found, wanted) in &form.dates {
                    let date = chosen(found, wanted);
                    ui.label(egui::RichText::new(format!("Folder:  {}", folder_name(date, &form.project, &form.camera))).strong());
                }
                widgets::switch(ui, pal, &mut form.again, "Also copy clips I copied before");
                if left_photos > 0 {
                    toggled = widgets::switch(ui, pal, &mut form.all, "Also copy photos and other files").changed();
                }
                let free = import::free_space(std::path::Path::new(destination));
                let free = free.filter(|_| !destination.is_empty()).map_or(String::new(), |b| format!(", {} free", size(b)));
                ui.label(egui::RichText::new(format!("{count} files, {}{free}", size(bytes))).color(pal.soft));
                if let Some(problem) = &form.problem {
                    ui.colored_label(theme::RED, problem);
                }
                ui.add_space(6.0);
                if primary(ui, pal, "Copy and check", !destination.is_empty()) {
                    *act = Some(Act::Start);
                }
            });
        });
    if toggled {
        let all = f.form.as_ref().is_some_and(|form| form.all);
        let mut dates = f.dates(all);
        if let Some(form) = &mut f.form {
            // keep what was typed
            for (found, wanted) in &mut dates {
                if let Some(typed) = form.dates.get(found) {
                    wanted.clone_from(typed);
                }
            }
            form.dates = dates;
        }
    }
    if !open {
        f.form = None;
    }
}

/// The date typed by the owner, or the one from the videos if the box was emptied.
fn chosen<'a>(found: &'a str, wanted: &'a str) -> &'a str {
    if clean(wanted).is_empty() {
        found
    } else {
        wanted
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn copy_window(ctx: &egui::Context, f: &mut Footage, pal: Palette) {
    if let Some(c) = &f.copying {
        match c.done.try_recv() {
            Ok(report) => {
                if report.failed.is_empty() && !report.stopped {
                    f.clips.iter_mut().for_each(|c| c.before = true);
                }
                f.result = Some((report, c.folders.clone(), c.left));
                f.copying = None;
            }
            Err(TryRecvError::Disconnected) => {
                f.result = Some((Report { failed: vec!["Copying stopped unexpectedly".into()], ..Report::default() }, Vec::new(), (0, 0)));
                f.copying = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
        }
    }
    let window = |title: &str| {
        egui::Window::new(title.to_string()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0])
    };
    if let Some(c) = &f.copying {
        window("Copying").show(ctx, |ui| {
            ui.set_width(360.0);
            let done = c.progress.done_bytes.load(Ordering::Relaxed);
            let files = c.progress.done_files.load(Ordering::Relaxed);
            ui.add(egui::ProgressBar::new(done as f32 / c.total_bytes.max(1) as f32).fill(pal.accent).show_percentage());
            ui.label(format!("File {} of {}: copying and checking", (files as usize + 1).min(c.total_files), c.total_files));
            ui.label(egui::RichText::new("Leave the card in until this finishes.").color(pal.soft));
            if ui.button("Stop").clicked() {
                c.progress.cancel.store(true, Ordering::Relaxed);
            }
        });
    }
    let mut close = false;
    if let Some((report, folders, left)) = &f.result {
        window(if report.all_safe() { "Copied and checked" } else { "Not finished" }).show(ctx, |ui| {
            ui.set_width(420.0);
            let good = report.copied + report.already;
            ui.label(format!("{good} of {} files copied and checked", report.total));
            if report.already > 0 {
                ui.label(format!("{} of them were copied before and are still there", report.already));
            }
            if report.all_safe() && f.problems.is_empty() {
                if *left == (0, 0) {
                    ui.label(egui::RichText::new("Every file on the card has a checked copy.").strong());
                    ui.label("Keep the card until you have a second copy of important work.");
                } else {
                    ui.label(egui::RichText::new("Every video has a checked copy.").strong());
                    let mut what = Vec::new();
                    if left.0 > 0 {
                        what.push(format!("{} photos", left.0));
                    }
                    if left.1 > 0 {
                        what.push(format!("{} other files", left.1));
                    }
                    let text = format!("Not copied: {}. Do not format the card until you have them.", what.join(" and "));
                    ui.colored_label(theme::RED, text);
                }
            } else {
                ui.colored_label(theme::RED, "Do not format the card yet.");
                egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                    for line in report.failed.iter().chain(&f.problems) {
                        ui.label(line);
                    }
                });
            }
            for folder in folders.iter().filter(|p| p.is_dir()) {
                if ui.link(folder.display().to_string()).on_hover_text("Show in Files").clicked() {
                    crate::platform::open_folder(folder);
                }
            }
            if widgets::primary(ui, pal, "OK").clicked() {
                close = true;
            }
        });
    }
    if close {
        f.result = None;
    }
}

/// The page, drawn where the video normally is.
pub fn show(ui: &mut Ui, app: &mut App, pal: Palette) {
    let ctx = ui.ctx().clone();
    let Some(mut f) = app.footage.take() else { return };
    f.take_news(&ctx);
    if let Some(chooser) = &f.destination {
        match chooser.try_recv() {
            Ok(Some(folder)) => {
                app.settings.footage_folder = folder.to_string_lossy().into_owned();
                app.settings.save();
                f.destination = None;
                if let Some(form) = &mut f.form {
                    form.problem = None;
                }
            }
            Ok(None) | Err(TryRecvError::Disconnected) => f.destination = None,
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
        }
    }
    let mut act = None;
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, 0.0, pal.panel);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(14.0)), |ui| {
        let found = app.card_info.get(&f.card.root);
        ui.add_enabled_ui(f.form.is_none() && f.copying.is_none() && f.result.is_none(), |ui| grid(ui, pal, &mut f, found, &mut act));
    });
    let folder = app.settings.footage_folder.clone();
    form_window(&ctx, &mut f, &folder, &mut act, pal);
    copy_window(&ctx, &mut f, pal);

    let mut keep = true;
    match act {
        Some(Act::Close) => keep = false,
        Some(Act::Play(path)) => {
            app.open(vec![path.to_string_lossy().into_owned()]);
            app.footage_hidden = true;
        }
        Some(Act::OpenForm) => f.form = Some(f.new_form(&app.settings.footage_camera)),
        Some(Act::Choose) if f.destination.is_none() => {
            let (send, receive) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = send.send(rfd::FileDialog::new().set_title("Save the footage in").pick_folder());
                ctx.request_repaint();
            });
            f.destination = Some(receive);
        }
        Some(Act::Start) => {
            if let Some(form) = &f.form {
                app.settings.footage_camera = form.camera.clone();
                app.settings.save();
            }
            f.start_copy(&ctx, PathBuf::from(&app.settings.footage_folder));
        }
        _ => {}
    }
    if keep && (!f.gone || f.busy()) {
        app.footage = Some(f);
    }
}
