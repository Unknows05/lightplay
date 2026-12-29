//! The camera card panel: what is on the card and how full it is.

use crate::import::{size, Summary};
use crate::theme::{self, Palette};
use crate::widgets;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

const AMBER: Color32 = Color32::from_rgb(0xe8, 0xa3, 0x3d);

/// "64 GB": the size printed on the card is a round number above what it holds.
fn label(total: u64) -> String {
    let gb = total as f64 / 1e9;
    let printed = [2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048].into_iter().find(|&p| p as f64 >= gb * 0.97);
    printed.map_or_else(|| size(total), |p| if p >= 1024 { format!("{} TB", p / 1024) } else { format!("{p} GB") })
}

fn state(used: f32) -> (&'static str, Option<Color32>) {
    if used >= 0.9 {
        ("Almost full", Some(theme::RED))
    } else if used >= 0.7 {
        ("Filling up", Some(AMBER))
    } else {
        ("Plenty of space", None)
    }
}

/// Draws the panel. With `button`, returns true when it is pressed.
pub fn card(ui: &mut Ui, pal: Palette, name: &str, found: Option<&Summary>, button: Option<&str>) -> bool {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 96.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect(rect, 18.0, pal.panel, Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);

    // the card itself, drawn with its clipped corner
    let c = pos2(rect.left() + 38.0, rect.center().y);
    let shape = [(-15.0, -22.0), (6.0, -22.0), (16.0, -12.0), (16.0, 22.0), (-15.0, 22.0)].map(|(x, y)| c + vec2(x, y));
    painter.add(egui::Shape::convex_polygon(shape.to_vec(), pal.hover, Stroke::new(1.6, pal.accent)));
    for i in 0..4 {
        let x = c.x - 9.0 + 5.0 * i as f32;
        painter.line_segment([pos2(x, c.y - 17.0), pos2(x, c.y - 10.0)], Stroke::new(2.0, pal.accent));
    }

    let left = rect.left() + 70.0;
    let room = if button.is_some() { 150.0 } else { 18.0 };
    let right = rect.right() - room;
    let text = painter.with_clip_rect(Rect::from_min_max(pos2(left, rect.top()), pos2(right, rect.bottom())));
    let title = text.text(pos2(left, rect.top() + 14.0), Align2::LEFT_TOP, name, FontId::proportional(17.0), pal.ink);
    let mut pressed = false;
    if let Some(words) = button {
        // laid out from the right, so a long word cannot push it over the edge
        let area = Rect::from_min_max(pos2(right, rect.center().y - 17.0), pos2(rect.right() - 16.0, rect.center().y + 17.0));
        let mut place = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::right_to_left(egui::Align::Center)));
        pressed = widgets::primary(&mut place, pal, words).clicked();
    }
    let Some(f) = found else {
        text.text(pos2(left, rect.top() + 44.0), Align2::LEFT_TOP, "Reading the card...", FontId::proportional(13.0), pal.soft);
        return pressed;
    };

    let used = if f.total > 0 { 1.0 - f.free as f32 / f.total as f32 } else { 0.0 };
    let (words, colour) = state(used);
    let tag = painter.layout_no_wrap(words.to_string(), FontId::proportional(12.0), colour.map_or(pal.soft, |_| Color32::WHITE));
    let tag_rect = Rect::from_min_size(pos2(title.right() + 10.0, title.center().y - 10.0), tag.size() + vec2(16.0, 6.0));
    if tag_rect.right() < right {
        painter.rect_filled(tag_rect, 10.0, colour.unwrap_or(pal.hover));
        painter.galley(tag_rect.min + vec2(8.0, 3.0), tag, pal.ink);
    }

    let mut facts = Vec::new();
    if !f.camera.is_empty() {
        facts.push(f.camera.clone());
    }
    facts.push(format!("{} card", label(f.total)));
    facts.push(format!("{} videos, {}", f.videos, size(f.video_bytes)));
    text.text(pos2(left, rect.top() + 40.0), Align2::LEFT_TOP, facts.join("  ·  "), FontId::proportional(13.0), pal.soft);

    // video, then everything else, then free
    let bar = Rect::from_min_max(pos2(left, rect.top() + 63.0), pos2(right, rect.top() + 70.0));
    painter.rect_filled(bar, 4.0, pal.line);
    let at = |share: f32| bar.left() + bar.width() * share.clamp(0.0, 1.0);
    painter.rect_filled(Rect::from_min_max(bar.min, pos2(at(used), bar.bottom())), 4.0, colour.unwrap_or(pal.soft));
    let video = if f.total > 0 { f.video_bytes as f32 / f.total as f32 } else { 0.0 };
    painter.rect_filled(Rect::from_min_max(bar.min, pos2(at(video.min(used)), bar.bottom())), 4.0, pal.accent);
    text.text(pos2(left, rect.top() + 75.0), Align2::LEFT_TOP, format!("{} free of {}", size(f.free), size(f.total)),
        FontId::proportional(12.0), pal.ink);
    pressed
}

#[cfg(test)]
mod tests {
    #[test]
    fn card_names_and_warnings() {
        assert_eq!(super::label(63_831_015_424), "64 GB");
        assert_eq!(super::label(1_000_000_000_000), "1 TB");
        assert_eq!(super::state(0.78).0, "Filling up");
        assert_eq!(super::state(0.95).0, "Almost full");
    }
}
