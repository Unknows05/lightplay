//! The Home page: frosted folders, and a small row of recently played files.

use crate::app::{file_name, has_ext, App, MEDIA_EXT};
use crate::clipinfo::{self, THUMB};
use crate::commands::Cmd;
use crate::import::Item;
use crate::panel;
use crate::settings::home;
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Ui};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;

pub const FOLDERS: [(&str, &str); 4] =
    [("open", "Open"), ("card", "Card footage"), ("recordings", "Recordings"), ("favorites", "Favorites")];

/// A picture from inside a file, sharp and blurred, and how long the file is.
struct Picture {
    sharp: TextureHandle,
    frosted: TextureHandle,
    seconds: f64,
}

type Loaded = (String, Option<Vec<u8>>, f64);

#[derive(Default)]
pub struct Home {
    /// when the page appeared, for the pop-up movement
    since: Option<Instant>,
    pictures: HashMap<String, Option<Picture>>,
    art: Vec<(TextureHandle, TextureHandle)>,
    worker: Option<(Sender<String>, Receiver<Loaded>)>,
    recordings: Vec<PathBuf>,
}

impl Home {
    pub fn left(&mut self) {
        self.since = None;
    }
}

fn texture(ctx: &egui::Context, name: &str, size: [usize; 2], rgba: &[u8]) -> TextureHandle {
    let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba);
    ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
}

/// Average the picture down to a few big pixels; stretched again it looks like frosted glass.
fn frost(size: [usize; 2], rgba: &[u8]) -> ([usize; 2], Vec<u8>) {
    let [w, h] = size;
    let (sw, sh) = (8, 6);
    let mut out = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh {
        for x in 0..sw {
            let mut sum = [0u32; 4];
            let mut n = 0;
            for row in y * h / sh..(y + 1) * h / sh {
                for col in x * w / sw..(x + 1) * w / sw {
                    for c in 0..4 {
                        sum[c] += rgba[(row * w + col) * 4 + c] as u32;
                    }
                    n += 1;
                }
            }
            out.extend(sum.map(|s| (s / n.max(1)) as u8));
        }
    }
    ([sw, sh], out)
}

/// Soft colour blobs, for a folder with nothing to show yet.
fn artwork(which: usize) -> Vec<u8> {
    const SETS: [[u32; 4]; 4] = [
        [0x2f6fa8, 0xd9453a, 0xffb070, 0x101820],
        [0x3b3a63, 0xe8763c, 0xb4232c, 0x8d7fb0],
        [0x06141a, 0x2b6f7a, 0xff5a3c, 0x7a1c18],
        [0x12305c, 0xd1603d, 0xf4a259, 0x2d67b0],
    ];
    let colours = SETS[which % 4];
    let rgb = |c: u32| [(c >> 16) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0];
    let mut out = Vec::new();
    for y in 0..90 {
        for x in 0..160 {
            let (u, v) = (x as f32 / 160.0, y as f32 / 90.0);
            // a slow wave bends the blobs, so they look like paint
            let u2 = u + 0.12 * (v * 7.0 + which as f32).sin();
            let v2 = v + 0.12 * (u * 9.0 - which as f32).cos();
            let mut colour = rgb(colours[0]);
            for (i, (cx, cy, r)) in [(0.15, 0.85, 0.6), (0.85, 0.12, 0.6), (0.55, 0.5, 0.4)].into_iter().enumerate() {
                let d = ((u2 - cx).powi(2) + (v2 - cy).powi(2)).sqrt();
                let t = (1.0 - d / r).clamp(0.0, 1.0);
                let t = t * t * (3.0 - 2.0 * t);
                let other = rgb(colours[i + 1]);
                for c in 0..3 {
                    colour[c] += (other[c] - colour[c]) * t;
                }
            }
            out.extend(colour.map(|c| (c * 255.0) as u8));
            out.push(255);
        }
    }
    out
}

fn worker(ctx: egui::Context) -> (Sender<String>, Receiver<Loaded>) {
    let (ask, wanted) = channel::<String>();
    let (send, done) = channel();
    std::thread::spawn(move || {
        for file in wanted {
            let path = Path::new(&file);
            let size = std::fs::metadata(path).map_or(0, |m| m.len());
            let item = Item { path: path.to_path_buf(), rel: PathBuf::new(), size, mtime: 0, video: true, owner: None };
            let seconds = clipinfo::read(&item, None).seconds;
            if send.send((file.clone(), clipinfo::thumbnail(path), seconds)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (ask, done)
}

impl Home {
    fn prepare(&mut self, ctx: &egui::Context, app_files: &[String]) {
        if self.since.is_none() {
            self.since = Some(Instant::now());
            self.recordings = recordings();
        }
        if self.art.is_empty() {
            for i in 0..FOLDERS.len() {
                let pixels = artwork(i);
                let (size, small) = frost([160, 90], &pixels);
                self.art.push((texture(ctx, &format!("art{i}"), [160, 90], &pixels), texture(ctx, &format!("frost{i}"), size, &small)));
            }
        }
        let (ask, done) = self.worker.get_or_insert_with(|| worker(ctx.clone()));
        while let Ok((file, pixels, seconds)) = done.try_recv() {
            let picture = pixels.map(|p| {
                let (size, small) = frost(THUMB, &p);
                Picture { sharp: texture(ctx, &file, THUMB, &p), frosted: texture(ctx, &format!("f{file}"), size, &small), seconds }
            });
            self.pictures.insert(file, picture);
        }
        for file in app_files {
            if !self.pictures.contains_key(file) && Path::new(file).is_file() {
                self.pictures.insert(file.clone(), None);
                let _ = ask.send(file.clone());
            }
        }
    }
}

/// Newest first.
pub fn recordings() -> Vec<PathBuf> {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = ["Videos/lightplay", "Music/lightplay"]
        .iter()
        .flat_map(|d| std::fs::read_dir(home().join(d)).into_iter().flatten().flatten())
        .filter(|e| has_ext(&e.path().to_string_lossy(), MEDIA_EXT))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|f| f.1).collect()
}

const W: f32 = 240.0;
const H: f32 = 180.0;

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far a rounded corner of radius `r` pulls the edge in, `x` from the side.
fn corner(x: f32, r: f32) -> f32 {
    if x >= r {
        0.0
    } else {
        r - (r * r - (r - x) * (r - x)).max(0.0).sqrt()
    }
}

/// Top and bottom of the back of the folder at x: its tab is on the right.
fn back_edges(x: f32) -> (f32, f32) {
    let top = 24.0 - 24.0 * smooth((x - 134.0) / 44.0);
    (top + if x < 120.0 { corner(x, 16.0) } else { corner(W - x, 16.0) }, 166.0 - corner(x.min(W - x), 16.0))
}

/// The glass front: its tab is on the left.
fn front_edges(x: f32) -> (f32, f32) {
    let top = 46.0 + 28.0 * smooth((x - 90.0) / 47.0);
    (top + if x < 120.0 { corner(x, 16.0) } else { corner(W - x, 15.0) }, H - corner(x.min(W - x), 16.0))
}

/// Fill a folder shape with a picture and/or a top-to-bottom colour, one thin strip at a time.
fn fill(
    ui: &Ui,
    at: &dyn Fn(f32, f32) -> Pos2,
    edges: fn(f32) -> (f32, f32),
    picture: Option<egui::TextureId>,
    colours: (Color32, Color32),
    outline: Stroke,
) {
    let mut mesh = egui::Mesh::with_texture(picture.unwrap_or_default());
    let (mut upper, mut lower) = (Vec::new(), Vec::new());
    for i in 0..=120 {
        let x = i as f32 * W / 120.0;
        let (top, bottom) = edges(x);
        for (y, colour) in [(top, colours.0), (bottom, colours.1)] {
            let uv = if picture.is_some() { pos2(x / W, y / H) } else { egui::epaint::WHITE_UV };
            mesh.vertices.push(egui::epaint::Vertex { pos: at(x, y), uv, color: colour });
        }
        upper.push(at(x, top));
        lower.push(at(x, bottom));
        if i > 0 {
            let n = mesh.vertices.len() as u32;
            mesh.indices.extend([n - 4, n - 3, n - 2, n - 2, n - 3, n - 1]);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
    // the outline also smooths the jagged edge
    lower.reverse();
    upper.extend(lower);
    if outline != Stroke::NONE {
        ui.painter().add(Shape::closed_line(upper, outline));
    }
}

/// Overshoot a little, like something popping up.
fn pop(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + t * t * (2.7 * t + 1.7)
}

struct Folder<'a> {
    name: &'a str,
    detail: String,
    sharp: egui::TextureId,
    frosted: egui::TextureId,
}

/// Returns (clicked, removed).
fn folder(ui: &mut Ui, pal: Palette, dark: bool, f: &Folder, scale: f32, age: f32) -> (egui::Response, bool) {
    let (rect, response) = ui.allocate_exact_size(vec2(W, H) * scale, Sense::click());
    let shown = (age / 0.45).clamp(0.0, 1.0);
    let grow = scale * (0.7 + 0.3 * pop(shown));
    let centre = rect.center() + vec2(0.0, 40.0 * (1.0 - pop(shown)));
    let remove_at = rect.right_top() + vec2(-10.0, 8.0) * scale;
    let over = response.hovered() || ui.rect_contains_pointer(Rect::from_center_size(remove_at, vec2(30.0, 30.0)));
    let lift = ui.ctx().animate_bool_with_time(response.id, over, 0.2);
    let at = move |x: f32, y: f32| centre + vec2(x - W / 2.0, y - H / 2.0) * grow;
    let fade = |c: Color32| c.gamma_multiply(shown);
    let white = fade(Color32::WHITE);

    let shadow = egui::epaint::Shadow { offset: [0, 14], blur: 30, spread: 0, color: fade(Color32::from_black_alpha(if dark { 130 } else { 55 })) };
    ui.painter().add(shadow.as_shape(Rect::from_min_max(at(8.0, 60.0), at(W - 8.0, H - 6.0)), egui::CornerRadius::same(16)));
    fill(ui, &at, back_edges, Some(f.sharp), (white, white), Stroke::NONE);
    // the sheet of paper slides up when the pointer is on the folder
    let paper = Rect::from_min_max(at(36.0, 30.0 - 18.0 * lift), at(W - 36.0, 140.0));
    ui.painter().rect_filled(paper, 12.0 * grow, fade(if dark { Color32::from_rgb(0xdf, 0xe6, 0xf3) } else { Color32::WHITE }));
    // and the front tips forward
    let front = move |x: f32, y: f32| at(x, H - (H - y) * (1.0 - 0.06 * lift));
    fill(ui, &front, front_edges, Some(f.frosted), (white, white), Stroke::NONE);
    let glass = if dark { Color32::from_rgb(0x0b, 0x12, 0x20) } else { Color32::WHITE };
    let tint = |a: u8| fade(Color32::from_rgba_unmultiplied(glass.r(), glass.g(), glass.b(), a));
    let edge = fade(Color32::from_white_alpha(if dark { 60 } else { 230 }));
    fill(ui, &front, front_edges, None, (tint(90), tint(238)), Stroke::new(1.2, edge));

    let painter = ui.painter();
    let font = |size: f32| FontId::proportional(size * grow);
    painter.text(front(18.0, 134.0), Align2::LEFT_BOTTOM, f.name, font(17.0), fade(pal.ink));
    painter.with_clip_rect(Rect::from_min_max(front(10.0, 130.0), front(W - 62.0, H)))
        .text(front(18.0, 154.0), Align2::LEFT_BOTTOM, &f.detail, font(13.0), fade(pal.soft));
    let button = Rect::from_min_max(front(W - 54.0, 126.0), front(W - 14.0, 166.0));
    painter.rect_filled(button, 13.0 * grow, fade(pal.accent));
    let c = button.center();
    let arm = 7.0 * grow;
    if f.name == "Open" {
        painter.line_segment([c - vec2(arm, 0.0), c + vec2(arm, 0.0)], Stroke::new(2.0, fade(pal.on_accent)));
        painter.line_segment([c - vec2(0.0, arm), c + vec2(0.0, arm)], Stroke::new(2.0, fade(pal.on_accent)));
    } else {
        for x in [-arm, 0.0, arm] {
            painter.circle_filled(c + vec2(x, 0.0), 2.2 * grow, fade(pal.on_accent));
        }
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, f.name));

    let mut removed = false;
    if over {
        let cross = ui.interact(Rect::from_center_size(remove_at, vec2(30.0, 30.0)), response.id.with("remove"), Sense::click())
            .on_hover_text("Remove from Home");
        let painter = ui.painter();
        painter.circle_filled(remove_at, 12.0, Color32::from_black_alpha(190));
        for d in [vec2(4.0, 4.0), vec2(4.0, -4.0)] {
            painter.line_segment([remove_at - d, remove_at + d], Stroke::new(1.8, Color32::WHITE));
        }
        removed = cross.clicked();
    }
    response.context_menu(|ui| {
        ui.set_width(210.0);
        if choice(ui, pal, bin, "Remove from Home") {
            removed = true;
            ui.close_menu();
        }
    });
    (response, removed)
}

fn dots(ui: &Ui, pal: Palette) {
    let rect = ui.max_rect();
    let mut y = rect.top() + 11.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 11.0;
        while x < rect.right() {
            ui.painter().circle_filled(pos2(x, y), 1.4, pal.line);
            x += 22.0;
        }
        y += 22.0;
    }
}

type Mark = fn(&Ui, Pos2, Stroke);

fn path(ui: &Ui, c: Pos2, stroke: Stroke, points: &[(f32, f32)]) {
    ui.painter().add(Shape::line(points.iter().map(|&(x, y)| c + vec2(x, y)).collect(), stroke));
}

fn video_mark(ui: &Ui, c: Pos2, s: Stroke) {
    path(ui, c, s, &[(-7.0, -6.0), (7.0, -6.0), (7.0, 6.0), (-7.0, 6.0), (-7.0, -6.0)]);
    path(ui, c, s, &[(-2.0, -3.0), (3.0, 0.0), (-2.0, 3.0), (-2.0, -3.0)]);
}

fn folder_mark(ui: &Ui, c: Pos2, s: Stroke) {
    path(ui, c, s, &[(-7.0, 6.0), (-7.0, -6.0), (-2.0, -6.0), (0.0, -3.0), (7.0, -3.0), (7.0, 6.0), (-7.0, 6.0)]);
}

fn link_mark(ui: &Ui, c: Pos2, s: Stroke) {
    ui.painter().circle_stroke(c, 7.0, s);
    path(ui, c, s, &[(-7.0, 0.0), (7.0, 0.0)]);
    for side in [-1.0, 1.0] {
        path(ui, c, s, &[(0.0, -7.0), (3.0 * side, -3.5), (3.5 * side, 0.0), (3.0 * side, 3.5), (0.0, 7.0)]);
    }
}

fn card_mark(ui: &Ui, c: Pos2, s: Stroke) {
    path(ui, c, s, &[(-5.0, -7.0), (2.0, -7.0), (6.0, -3.0), (6.0, 7.0), (-5.0, 7.0), (-5.0, -7.0)]);
    for x in [-2.0, 1.0] {
        path(ui, c, s, &[(x, -4.5), (x, -1.5)]);
    }
}

fn record_mark(ui: &Ui, c: Pos2, s: Stroke) {
    ui.painter().circle_stroke(c, 7.0, s);
    ui.painter().circle_filled(c, 3.0, s.color);
}

fn star_mark(ui: &Ui, c: Pos2, s: Stroke) {
    let points: Vec<(f32, f32)> = (0..=10)
        .map(|i| {
            let angle = std::f32::consts::PI * (i as f32 / 5.0 - 0.5);
            let r = if i % 2 == 0 { 7.5 } else { 3.4 };
            (r * angle.cos(), r * angle.sin())
        })
        .collect();
    path(ui, c, s, &points);
}

/// One line of a drop-down list: a tinted icon and a name, lit up under the pointer.
fn choice(ui: &mut Ui, pal: Palette, mark: Mark, label: &str) -> bool {
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(area, 11.0, pal.hover);
    }
    let badge = Rect::from_center_size(pos2(area.left() + 20.0, area.center().y), vec2(28.0, 28.0));
    let colour = if response.hovered() { pal.on_accent } else { pal.accent };
    ui.painter().rect_filled(badge, 9.0, if response.hovered() { pal.accent } else { pal.hover });
    mark(ui, badge.center(), Stroke::new(1.4, colour));
    let clip = Rect::from_min_max(area.min, pos2(area.right() - 8.0, area.bottom()));
    ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())).text(
        pos2(badge.right() + 10.0, area.center().y), Align2::LEFT_CENTER, label, FontId::proportional(14.0), pal.ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.clicked()
}

/// The files listed inside the Recordings and Favorites folders.
fn file_list(ui: &mut Ui, pal: Palette, mark: Mark, files: &[String], play: &mut Option<String>) {
    ui.set_width(260.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    if files.is_empty() {
        ui.add_space(6.0);
        ui.vertical_centered(|ui| ui.label(egui::RichText::new("Nothing here yet").color(pal.soft)));
        ui.add_space(6.0);
    }
    for file in files.iter().take(8) {
        if choice(ui, pal, mark, &file_name(file)) {
            *play = Some(file.clone());
        }
    }
}

fn time_left(app: &App, file: &str, seconds: f64) -> String {
    let left = seconds - app.settings.position(file).unwrap_or(0.0);
    if !Path::new(file).is_file() && !file.contains("://") {
        "Not found".into()
    } else if seconds <= 0.0 {
        String::new()
    } else if left >= 90.0 {
        format!("{:.0} min left", left / 60.0)
    } else {
        format!("{:.0} sec left", left.max(0.0))
    }
}

fn bin(ui: &Ui, c: Pos2, stroke: Stroke) {
    let line = |points: &[(f32, f32)]| {
        ui.painter().add(Shape::line(points.iter().map(|&(x, y)| c + vec2(x, y)).collect(), stroke));
    };
    line(&[(-6.0, -3.5), (6.0, -3.5)]);
    line(&[(-2.0, -3.5), (-2.0, -6.0), (2.0, -6.0), (2.0, -3.5)]);
    line(&[(-4.5, -3.5), (-3.5, 6.0), (3.5, 6.0), (4.5, -3.5)]);
}

fn eye_off(ui: &Ui, c: Pos2, stroke: Stroke) {
    let lid = |up: f32| (0..=12).map(|i| c + vec2(-7.0 + i as f32 * 14.0 / 12.0, up * (std::f32::consts::PI * i as f32 / 12.0).sin())).collect();
    ui.painter().add(Shape::line(lid(-4.5), stroke));
    ui.painter().add(Shape::line(lid(4.5), stroke));
    ui.painter().circle_stroke(c, 2.0, stroke);
    ui.painter().line_segment([c + vec2(-6.0, 6.0), c + vec2(6.0, -6.0)], stroke);
}

/// An icon and a word that light up together.
fn pill(ui: &mut Ui, pal: Palette, area: Rect, label: &str, icon: fn(&Ui, Pos2, Stroke), tip: &str) -> bool {
    let response = ui.interact(area, egui::Id::new(("pill", label)), Sense::click()).on_hover_text(tip);
    if response.hovered() {
        ui.painter().rect_filled(area, 14.0, pal.hover);
    }
    let colour = if response.hovered() { pal.accent } else { pal.soft };
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(13.0), colour);
    let start = area.center().x - (14.0 + 7.0 + galley.size().x) / 2.0;
    icon(ui, pos2(start + 7.0, area.center().y), Stroke::new(1.4, colour));
    ui.painter().galley(pos2(start + 21.0, area.center().y - galley.size().y / 2.0), galley, colour);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.clicked()
}

fn recent_row(ui: &mut Ui, app: &mut App, page: &Home, pal: Palette, play: &mut Option<String>) {
    let width = (ui.available_width() - 48.0).min(1060.0);
    let count = ((width / 230.0) as usize).clamp(1, 4).min(app.settings.recent.len());
    let files: Vec<String> = app.settings.recent.iter().take(count).cloned().collect();
    let card = (width - 12.0 * 3.0) / ((width / 230.0).floor().clamp(1.0, 4.0));
    let total = card * count as f32 + 12.0 * (count as f32 - 1.0);
    let row_width = total.max(width.min(520.0));
    let left = (ui.available_width() - row_width) / 2.0;
    let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    let line = Rect::from_min_size(pos2(header.left() + left, header.top()), vec2(row_width, header.height()));
    ui.painter().text(line.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, "Recently played", FontId::proportional(15.0), pal.ink);
    // both actions share one rounded bar, like the menu at the top
    let bar = Rect::from_min_max(pos2(line.right() - 194.0, line.center().y - 17.0), pos2(line.right(), line.center().y + 17.0));
    ui.painter().rect(bar, 17.0, pal.panel, Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
    let clear = Rect::from_min_size(bar.min + vec2(3.0, 3.0), vec2(100.0, 28.0));
    let hide = Rect::from_min_size(pos2(clear.right(), clear.top()), vec2(88.0, 28.0));
    if pill(ui, pal, clear, "Clear list", bin, "Empty this list. The files stay.") {
        app.settings.recent.clear();
        app.settings.positions.clear();
        app.settings.save();
    }
    if pill(ui, pal, hide, "Hide", eye_off, "Hide this list. Switch it on again in Settings.") {
        app.settings.show_recent = false;
        app.settings.save();
    }
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
    let mut x = row.left() + left;
    for file in files {
        let area = Rect::from_min_size(pos2(x, row.top()), vec2(card, 56.0));
        x += card + 12.0;
        let response = ui.interact(area, egui::Id::new(("recent", &file)), Sense::click()).on_hover_text(&file);
        let cross_at = pos2(area.right() - 16.0, area.center().y);
        let cross = ui.interact(Rect::from_center_size(cross_at, vec2(26.0, 30.0)), egui::Id::new(("forget", &file)), Sense::click())
            .on_hover_text("Take it off this list. The file stays.");
        let painter = ui.painter();
        painter.rect(area, 14.0, if response.hovered() { pal.hover } else { pal.panel }, Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
        let thumb = Rect::from_min_size(area.min + vec2(7.0, 8.0), vec2(70.0, 40.0));
        painter.rect_filled(thumb, 8.0, pal.hover);
        let picture = page.pictures.get(&file).and_then(Option::as_ref);
        let seconds = picture.map_or(0.0, |p| p.seconds);
        if let Some(p) = picture {
            egui::Image::new(&p.sharp).corner_radius(8.0).paint_at(ui, thumb);
        }
        let painter = ui.painter();
        if let Some(position) = app.settings.position(&file).filter(|_| seconds > 0.0) {
            let done = (position / seconds).clamp(0.0, 1.0) as f32;
            painter.rect_filled(Rect::from_min_size(pos2(thumb.left(), thumb.bottom() - 4.0), vec2(thumb.width() * done, 4.0)), 2.0, pal.accent);
        }
        let text = painter.with_clip_rect(Rect::from_min_max(pos2(thumb.right() + 6.0, area.top()), pos2(cross_at.x - 12.0, area.bottom())));
        text.text(pos2(thumb.right() + 9.0, area.center().y - 1.0), Align2::LEFT_BOTTOM, file_name(&file), FontId::proportional(13.0), pal.ink);
        text.text(pos2(thumb.right() + 9.0, area.center().y + 1.0), Align2::LEFT_TOP, time_left(app, &file, seconds), FontId::proportional(12.0), pal.soft);
        for d in [vec2(3.5, 3.5), vec2(3.5, -3.5)] {
            painter.line_segment([cross_at - d, cross_at + d], Stroke::new(1.4, if cross.hovered() { pal.ink } else { pal.soft }));
        }
        response.context_menu(|ui| crate::ui::folder_item(ui, &file));
        if cross.clicked() {
            app.settings.forget_recent(&file);
            app.settings.save();
        } else if response.clicked() {
            *play = Some(file);
        }
    }
}

pub fn show(ui: &mut Ui, app: &mut App, pal: Palette) {
    let mut page = std::mem::take(&mut app.home);
    let dark = app.settings.dark;
    let ctx = ui.ctx().clone();
    let recent: Vec<String> = app.settings.recent.iter().take(4).cloned().collect();
    let mut wanted = recent.clone();
    wanted.extend(app.settings.favorites.first().cloned());
    page.prepare(&ctx, &wanted);
    let newest = page.recordings.first().map(|p| p.to_string_lossy().into_owned());
    if let Some(file) = &newest {
        page.prepare(&ctx, std::slice::from_ref(file));
    }
    let age = page.since.map_or(9.0, |s| s.elapsed().as_secs_f32());
    if age < 1.0 {
        ctx.request_repaint();
    }

    let area = ui.max_rect();
    ui.painter().rect_filled(area, 0.0, pal.panel);
    dots(ui, pal);
    let background = ui.interact(area, egui::Id::new("home"), Sense::click());
    if background.secondary_clicked() {
        app.menu.toggle();
    }

    let mut play = None;
    let mut removed = None;
    let mut run = None;
    let recordings: Vec<String> = page.recordings.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    egui::ScrollArea::vertical().id_salt("home-scroll").auto_shrink(false).show(ui, |ui| {
        let offered = |i: &usize| FOLDERS[*i].0 != "recordings" || crate::platform::LINUX_EXTRAS;
        let shown: Vec<usize> = (0..FOLDERS.len())
            .filter(offered)
            .filter(|&i| app.settings.home_folders.iter().any(|f| f == FOLDERS[i].0))
            .collect();
        let missing: Vec<usize> = (0..FOLDERS.len()).filter(offered).filter(|i| !shown.contains(i)).collect();
        let tiles = shown.len() + usize::from(!missing.is_empty());
        let gap = 30.0;
        let width = ui.available_width() - 40.0;
        // shrink to fit in one row, and only wrap when they would get too small
        let mut columns = tiles.max(1);
        while columns > 1 && (width - gap * (columns - 1) as f32) / (columns as f32) < W * 0.72 {
            columns -= 1;
        }
        let scale = ((width - gap * (columns - 1) as f32) / (columns as f32 * W)).min(1.0);
        let rows = tiles.div_ceil(columns).max(1);
        let recent_shown = app.settings.show_recent && !app.settings.recent.is_empty();
        let height = rows as f32 * (H * scale + gap) + if recent_shown { 130.0 } else { 0.0 };
        let card = app.cards.first().cloned().filter(|_| app.footage.is_none());
        let height = height + if card.is_some() { 116.0 } else { 0.0 };
        ui.add_space(((area.height() - height) / 2.0).max(if card.is_some() { 14.0 } else { 36.0 }));
        if let Some(card) = card {
            let width = (ui.available_width() - 40.0).min(760.0);
            let found = app.card_info.get(&card.root);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - width) / 2.0);
                ui.allocate_ui(vec2(width, 96.0), |ui| {
                    if panel::card(ui, pal, &card.name, found, Some("Show footage")) {
                        run = Some(Cmd::CardFootage);
                    }
                });
            });
            ui.add_space(20.0);
        }
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for row in 0..rows {
            let in_row = (tiles - row * columns).min(columns);
            let row_width = in_row as f32 * W * scale + gap * (in_row as f32 - 1.0);
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - row_width) / 2.0).max(0.0));
                for tile in row * columns..row * columns + in_row {
                    let Some(&i) = shown.get(tile) else {
                        add_tile(ui, app, pal, &missing, scale);
                        continue;
                    };
                    let (key, name) = FOLDERS[i];
                    let inside = match key {
                        "open" => app.settings.recent.first().cloned(),
                        "recordings" => newest.clone(),
                        "favorites" => app.settings.favorites.first().cloned(),
                        _ => None,
                    };
                    let detail = match key {
                        "open" => "a video or folder".to_string(),
                        "card" => app.cards.first().map_or("No card".to_string(), |c| c.name.clone()),
                        "recordings" => format!("{} files", recordings.len()),
                        _ => format!("{} videos", app.settings.favorites.len()),
                    };
                    let picture = inside.and_then(|f| page.pictures.get(&f)).and_then(Option::as_ref);
                    let (sharp, frosted) = picture.map_or((page.art[i].0.id(), page.art[i].1.id()), |p| (p.sharp.id(), p.frosted.id()));
                    let look = Folder { name, detail, sharp, frosted };
                    let (response, gone) = folder(ui, pal, dark, &look, scale, age - tile as f32 * 0.09);
                    if gone {
                        removed = Some(key);
                        continue;
                    }
                    let id = egui::Id::new(("folder-list", key));
                    let clicked = response.clicked();
                    match key {
                        "card" if clicked => run = Some(Cmd::CardFootage),
                        "card" => {}
                        _ => {
                            if clicked {
                                ui.memory_mut(|m| m.toggle_popup(id));
                            }
                            egui::popup_below_widget(ui, id, &response, egui::PopupCloseBehavior::CloseOnClick, |ui| match key {
                                "open" => {
                                    ui.set_width(210.0);
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    let items: [(&str, Mark, Cmd); 3] = [
                                        ("Open a video", video_mark, Cmd::Open),
                                        ("Open a folder", folder_mark, Cmd::OpenFolder),
                                        ("Open a web link", link_mark, Cmd::OpenUrl),
                                    ];
                                    for (label, mark, cmd) in items {
                                        if choice(ui, pal, mark, label) {
                                            run = Some(cmd);
                                        }
                                    }
                                }
                                "recordings" => file_list(ui, pal, record_mark, &recordings, &mut play),
                                _ => file_list(ui, pal, star_mark, &app.settings.favorites, &mut play),
                            });
                        }
                    }
                }
            });
        }
        if recent_shown {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            ui.add_space(8.0);
            recent_row(ui, app, &page, pal, &mut play);
            ui.add_space(12.0);
        }
    });

    app.home = page;
    if let Some(key) = removed {
        app.settings.home_folders.retain(|f| f != key);
        app.settings.save();
    }
    if let Some(cmd) = run {
        app.run(&ctx, cmd);
    }
    if let Some(file) = play {
        app.open(vec![file]);
    }
}

/// The dashed tile that brings removed folders back.
fn add_tile(ui: &mut Ui, app: &mut App, pal: Palette, missing: &[usize], scale: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(W, H) * scale, Sense::click());
    let inner = Rect::from_min_max(rect.min + vec2(0.0, 46.0) * scale, rect.max);
    let colour = if response.hovered() { pal.accent } else { pal.soft };
    let corners = [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom(), inner.left_top()];
    ui.painter().rect_filled(inner, 16.0, pal.panel.gamma_multiply(0.7));
    ui.painter().extend(Shape::dashed_line(&corners, Stroke::new(1.4, colour), 8.0, 6.0));
    ui.painter().text(inner.center(), Align2::CENTER_CENTER, "+  Add folder", FontId::proportional(15.0), colour);
    let id = egui::Id::new("add-folder");
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    egui::popup_below_widget(ui, id, &response, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_width(210.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        let marks: [Mark; 4] = [folder_mark, card_mark, record_mark, star_mark];
        for &i in missing {
            if choice(ui, pal, marks[i], FOLDERS[i].1) {
                app.settings.home_folders.push(FOLDERS[i].0.to_string());
                app.settings.save();
            }
        }
    });
}
