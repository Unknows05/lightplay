//! The warm light colours and the dark blue ones (design/home-preview3.html).

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Palette {
    pub panel: Color32,
    pub ink: Color32,
    pub soft: Color32,
    pub line: Color32,
    pub hover: Color32,
    pub accent: Color32,
    /// text and icons drawn on top of the accent colour
    pub on_accent: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const RED: Color32 = rgb(0xd64535);

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette { panel: rgb(0x0f1a2e), ink: rgb(0xe8eef9), soft: rgb(0x8fa2c2), line: rgb(0x22324f),
            hover: rgb(0x182742), accent: rgb(0xf4a259), on_accent: rgb(0x2a1a10) }
    } else {
        Palette { panel: rgb(0xfffaf3), ink: rgb(0x33261f), soft: rgb(0x8b776a), line: rgb(0xeadccb),
            hover: rgb(0xf5e9da), accent: rgb(0xc9552f), on_accent: Color32::WHITE }
    }
}

/// Ubuntu's own font when it is there, otherwise the built-in one.
pub fn load_font(ctx: &egui::Context) {
    let dir = "/usr/share/fonts/truetype/ubuntu/";
    let Some(bytes) = ["Ubuntu-R.ttf", "Ubuntu[wdth,wght].ttf"].iter().find_map(|f| std::fs::read(format!("{dir}{f}")).ok())
    else {
        return;
    };
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("ubuntu".into(), Arc::new(FontData::from_owned(bytes)));
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "ubuntu".into());
    ctx.set_fonts(fonts);
}


pub fn apply(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.extreme_bg_color = if dark { rgb(0x0b1220) } else { Color32::WHITE };
    v.faint_bg_color = p.hover;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.ink);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(14);
    // `fill` is for tracks and boxes, `button` for the face of a button
    for (w, fill, button, edge, ink) in [
        (&mut v.widgets.noninteractive, p.panel, p.panel, p.line, p.ink),
        (&mut v.widgets.inactive, p.line, p.panel, p.line, p.ink),
        (&mut v.widgets.hovered, p.line, p.hover, p.accent, p.ink),
        // (bold headings take their colour from `active`, so it stays ink)
        (&mut v.widgets.active, p.line, p.line, p.accent, p.ink),
        (&mut v.widgets.open, p.line, p.hover, p.line, p.ink),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = button;
        w.bg_stroke = Stroke::new(1.0, edge);
        w.fg_stroke = Stroke::new(1.0, ink);
        w.corner_radius = CornerRadius::same(11);
        w.expansion = 0.0;
    }
    v.slider_trailing_fill = true;
    ctx.all_styles_mut(|style| {
        style.spacing.button_padding = egui::vec2(14.0, 6.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.item_spacing = egui::vec2(8.0, 7.0);
        style.spacing.window_margin = egui::Margin::same(16);
    });
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.set_visuals(v);
}
