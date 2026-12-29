//! Hand-drawn icons and buttons, so nothing depends on an icon font.

use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, Ui};

#[derive(Clone, Copy)]
pub enum Icon {
    Play, Pause, Rewind, Forward, Folder, Sound, Muted, Subtitles, Playlist, Full, More,
    Moon, Sun, Chevron, Check, Minimise, Maximise, Close,
}

/// Draw an icon on a 24 x 24 grid centred on `c`.
pub fn icon(painter: &Painter, icon: Icon, c: Pos2, scale: f32, color: Color32) {
    let p = |x: f32, y: f32| pos2(c.x + (x - 12.0) * scale, c.y + (y - 12.0) * scale);
    let stroke = Stroke::new(1.8 * scale, color);
    let line = |points: &[(f32, f32)]| {
        painter.add(egui::Shape::line(points.iter().map(|&(x, y)| p(x, y)).collect(), stroke));
    };
    let fill = |points: &[(f32, f32)]| {
        painter.add(egui::Shape::convex_polygon(points.iter().map(|&(x, y)| p(x, y)).collect(), color, Stroke::NONE));
    };
    let block = |x0: f32, y0: f32, x1: f32, y1: f32| {
        painter.rect_filled(Rect::from_min_max(p(x0, y0), p(x1, y1)), 1.0, color);
    };
    match icon {
        Icon::Play => fill(&[(8.0, 5.0), (19.0, 12.0), (8.0, 19.0)]),
        Icon::Pause => {
            block(7.0, 5.0, 10.5, 19.0);
            block(13.5, 5.0, 17.0, 19.0);
        }
        Icon::Rewind => {
            fill(&[(11.0, 7.0), (11.0, 17.0), (4.0, 12.0)]);
            fill(&[(20.0, 7.0), (20.0, 17.0), (13.0, 12.0)]);
        }
        Icon::Forward => {
            fill(&[(4.0, 7.0), (11.0, 12.0), (4.0, 17.0)]);
            fill(&[(13.0, 7.0), (20.0, 12.0), (13.0, 17.0)]);
        }
        Icon::Folder => line(&[(3.0, 18.0), (3.0, 6.0), (9.0, 6.0), (11.0, 9.0), (21.0, 9.0), (21.0, 18.0), (3.0, 18.0)]),
        Icon::Sound | Icon::Muted => {
            line(&[(4.0, 9.0), (8.0, 9.0), (13.0, 5.0), (13.0, 19.0), (8.0, 15.0), (4.0, 15.0), (4.0, 9.0)]);
            if matches!(icon, Icon::Sound) {
                line(&[(16.5, 8.5), (18.2, 12.0), (16.5, 15.5)]);
            } else {
                line(&[(16.0, 9.0), (21.0, 15.0)]);
                line(&[(21.0, 9.0), (16.0, 15.0)]);
            }
        }
        Icon::Subtitles => {
            line(&[(3.0, 5.0), (21.0, 5.0), (21.0, 19.0), (3.0, 19.0), (3.0, 5.0)]);
            line(&[(7.0, 15.0), (11.0, 15.0)]);
            line(&[(14.0, 15.0), (17.0, 15.0)]);
        }
        Icon::Playlist => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(4.0, 12.0), (20.0, 12.0)]);
            line(&[(4.0, 17.0), (13.0, 17.0)]);
        }
        Icon::Full => {
            line(&[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]);
            line(&[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]);
            line(&[(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)]);
            line(&[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]);
        }
        Icon::More => {
            for x in [5.0, 12.0, 19.0] {
                painter.circle_filled(p(x, 12.0), 1.8 * scale, color);
            }
        }
        Icon::Moon => {
            // outer circle, then the bite taken out of its upper right
            let mut points = Vec::new();
            for i in 0..=24 {
                let a = (20.0 + 250.0 * i as f32 / 24.0).to_radians();
                points.push((12.0 + 8.5 * a.cos(), 12.0 + 8.5 * a.sin()));
            }
            points.extend([(10.0, 8.5), (12.0, 13.0), (15.5, 14.8), points[0]]);
            line(&points);
        }
        Icon::Sun => {
            painter.circle_stroke(p(12.0, 12.0), 4.0 * scale, stroke);
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                line(&[(12.0 + 7.0 * a.cos(), 12.0 + 7.0 * a.sin()), (12.0 + 9.5 * a.cos(), 12.0 + 9.5 * a.sin())]);
            }
        }
        Icon::Chevron => line(&[(9.0, 5.0), (16.0, 12.0), (9.0, 19.0)]),
        Icon::Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.5)]),
        Icon::Minimise => line(&[(6.0, 12.0), (18.0, 12.0)]),
        Icon::Maximise => line(&[(6.0, 6.0), (18.0, 6.0), (18.0, 18.0), (6.0, 18.0), (6.0, 6.0)]),
        Icon::Close => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
    }
}

/// A button shrinks a little while held down.
fn pressed_scale(response: &Response) -> f32 {
    if response.is_pointer_button_down_on() { 0.92 } else { 1.0 }
}

/// Icon with a word under it (or only the icon when space is tight).
pub fn tool(ui: &mut Ui, pal: Palette, what: Icon, label: &str, active: bool, words: bool) -> Response {
    let size = if words { vec2(70.0, 48.0) } else { vec2(38.0, 44.0) };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let s = pressed_scale(&response);
    let painter = ui.painter();
    if response.hovered() && ui.is_enabled() {
        painter.rect_filled(rect.shrink((1.0 - s) * 20.0), 12.0, pal.hover);
    }
    let color = if active { pal.accent } else { pal.ink };
    let icon_at = if words { pos2(rect.center().x, rect.top() + 17.0) } else { rect.center() };
    icon(painter, what, icon_at, 0.9 * s, color);
    if words {
        let color = if active { pal.accent } else if response.hovered() { pal.ink } else { pal.soft };
        painter.text(pos2(rect.center().x, rect.bottom() - 10.0), Align2::CENTER_CENTER, label, FontId::proportional(11.5), color);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    if words { response } else { response.on_hover_text(label) }
}

/// A round button; `filled` is the big play button.
pub fn round(ui: &mut Ui, pal: Palette, what: Icon, tip: &str, diameter: f32, filled: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::click());
    let s = pressed_scale(&response) * if filled && response.hovered() { 1.04 } else { 1.0 };
    let painter = ui.painter();
    if filled {
        painter.circle_filled(rect.center(), diameter / 2.0 * s, pal.accent);
        icon(painter, what, rect.center(), 1.1 * s, pal.on_accent);
    } else {
        if response.hovered() && ui.is_enabled() {
            painter.circle_filled(rect.center(), diameter / 2.0 * s, pal.hover);
        }
        icon(painter, what, rect.center(), diameter / 40.0 * s, pal.ink);
    }
    response.on_hover_text(tip)
}

/// The logo: two layered play arrows on a dark tile.
pub fn logo(painter: &Painter, rect: Rect) {
    let s = rect.width() / 64.0;
    let p = |x: f32, y: f32| rect.min + vec2(x, y) * s;
    painter.rect_filled(rect, 16.0 * s, Color32::from_rgb(0x3b, 0x2f, 0x2a));
    for (x, color) in [(14.0, Color32::from_rgb(0xf4, 0xa2, 0x59)), (30.0, Color32::from_rgba_unmultiplied(0xd1, 0x60, 0x3d, 230))] {
        painter.add(egui::Shape::convex_polygon(
            vec![p(x, 17.0), p(x + 24.0, 32.0), p(x, 47.0)],
            color,
            Stroke::NONE,
        ));
    }
}

/// A name with an on/off switch at the end of the line.
pub fn switch(ui: &mut Ui, pal: Palette, on: &mut bool, label: &str) -> Response {
    let width = ui.available_width();
    let text = ui.painter().layout(label.to_string(), FontId::proportional(14.0), pal.ink, width - 52.0);
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, text.size().y.max(24.0) + 8.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(response.id, *on, 0.18);
    let painter = ui.painter();
    painter.galley(pos2(rect.left(), rect.center().y - text.size().y / 2.0), text, pal.ink);
    let track = Rect::from_min_size(pos2(rect.right() - 38.0, rect.center().y - 11.0), vec2(38.0, 22.0));
    painter.rect_filled(track, 11.0, if *on { pal.accent } else { pal.line });
    painter.circle_filled(pos2(track.left() + 11.0 + 16.0 * t, track.center().y), 9.0, Color32::WHITE);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label));
    response
}

/// The main button of a box.
pub fn primary(ui: &mut Ui, pal: Palette, label: &str) -> Response {
    let text = egui::RichText::new(label).strong().color(pal.on_accent);
    ui.scope(|ui| {
        // room around the word, so it stays in the middle
        ui.spacing_mut().button_padding = vec2(28.0, 8.0);
        ui.add(egui::Button::new(text).fill(pal.accent).stroke(Stroke::NONE).corner_radius(17.0).min_size(vec2(0.0, 34.0)))
    })
    .inner
}
