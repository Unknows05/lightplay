//! LightPlay: a video player with camera card copy and check.

mod app;
mod awake;
mod card;
mod clipinfo;
mod commands;
mod footage;
mod home;
mod import;
mod more;
mod mpv;
mod record;
mod settings;
mod system;
mod theme;
mod ui;
mod video;
mod widgets;

use eframe::egui;

/// Turn a command line argument (path, file:// link or URL) into something mpv can open.
/// Relative paths are made absolute so that "recent files" still work later.
fn argument(raw: String) -> String {
    if let Some(rest) = raw.strip_prefix("file://") {
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        return percent_decode(rest);
    }
    if raw.contains("://") {
        return raw;
    }
    std::path::absolute(&raw).map(|p| p.to_string_lossy().into_owned()).unwrap_or(raw)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("Usage: lightplay [/fullscreen] [files, folders or URLs...]");
        return Ok(());
    }
    if args.iter().any(|a| a == "--version") {
        println!("lightplay {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // these two open no window
    if args.iter().any(|a| a == "--watch-cards") {
        system::watch();
        return Ok(());
    }
    if args.iter().any(|a| a == "--install-watcher") {
        system::install_watcher();
        return Ok(());
    }
    let show_card = args.iter().any(|a| a == "--footage");
    let fullscreen = args.iter().any(|a| a == "/fullscreen" || a == "--fullscreen");
    let files: Vec<String> = args
        .into_iter()
        .filter(|a| a != "/fullscreen" && a != "--fullscreen" && a != "--footage")
        .map(argument)
        .collect();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("lightplay")
            .with_title("LightPlay")
            .with_inner_size([960.0, 620.0])
            .with_min_inner_size([520.0, 360.0])
            // the app draws its own title bar, in the theme's colours
            .with_decorations(false)
            .with_drag_and_drop(true)
            .with_fullscreen(fullscreen),
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native("lightplay", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, files, show_card)?))))
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_links_and_urls() {
        assert_eq!(super::argument("file:///tmp/My%20Film%20%231.mkv".into()), "/tmp/My Film #1.mkv");
        assert_eq!(super::argument("https://example.com/a.mp4".into()), "https://example.com/a.mp4");
        assert!(super::argument("a.mkv".into()).starts_with('/'));
        assert_eq!(super::percent_decode("100%"), "100%");
    }
}
