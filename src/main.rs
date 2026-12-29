//! LightPlay: a video player with camera card copy and check.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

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
mod panel;
mod platform;
mod record;
mod recorder_page;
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
        let path = percent_decode(rest);
        // Windows links look like file:///C:/film.mp4
        return match path.strip_prefix('/') {
            Some(p) if cfg!(windows) && p.as_bytes().get(1) == Some(&b':') => p.to_string(),
            _ => path,
        };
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
    // used to check a fresh install: can it load its parts and read this clip?
    if args.first().is_some_and(|a| a == "--self-test") {
        std::process::exit(self_test(args.get(1).map(String::as_str).unwrap_or_default()));
    }
    // the recorder and the key that drives it open no window either
    if args.first().is_some_and(|a| a == "--record") {
        record::run(args.get(1).map(String::as_str).unwrap_or_default());
        return Ok(());
    }
    if args.first().is_some_and(|a| a == "--record-toggle") {
        if let Err(why) = record::toggle() {
            let _ = std::process::Command::new("notify-send").args(["-a", "LightPlay", "LightPlay", &why]).status();
        }
        return Ok(());
    }
    if args.first().is_some_and(|a| a == "--set-hotkey") {
        let keys = args.get(1).filter(|k| *k != "off").map(String::as_str).unwrap_or_default();
        match system::set_hotkey(keys) {
            Ok(()) => return Ok(()),
            Err(why) => {
                eprintln!("lightplay: {why}");
                std::process::exit(1);
            }
        }
    }
    let show_card = args.iter().any(|a| a == "--footage");
    let show_recorder = args.iter().any(|a| a == "--record-page");
    let fullscreen = args.iter().any(|a| a == "/fullscreen" || a == "--fullscreen");
    let files: Vec<String> = args
        .into_iter()
        .filter(|a| a != "/fullscreen" && a != "--fullscreen" && a != "--footage" && a != "--record-page")
        .map(argument)
        .collect();

    let window = egui::ViewportBuilder::default()
        .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/lightplay-256.png")).unwrap_or_default())
            .with_app_id("lightplay")
            .with_title("LightPlay")
            .with_inner_size([960.0, 620.0])
            .with_min_inner_size([520.0, 360.0])
            .with_drag_and_drop(true)
            .with_fullscreen(fullscreen);
    // The app draws its own title bar in the theme's colours. macOS keeps its three buttons over it.
    let window = if cfg!(target_os = "macos") {
        window.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false)
    } else {
        window.with_decorations(false)
    };
    let options = eframe::NativeOptions {
        viewport: window,
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "lightplay",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc, files, show_card)?;
            if show_recorder {
                app.show_recorder(record::Source::Screen, &cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
}

/// Exit code 0 when the video library loads, opens the clip, and the helpers answer.
fn self_test(clip: &str) -> i32 {
    let mpv = match mpv::Mpv::new(&[("config", "no"), ("vo", "null"), ("ao", "null"), ("ytdl", "no")]) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("self-test: {e}");
            return 1;
        }
    };
    mpv.command(&["loadfile", clip]);
    let started = std::time::Instant::now();
    let loaded = loop {
        if mpv.events().iter().any(|e| matches!(e, mpv::PlayerEvent::FileLoaded)) {
            break true;
        }
        if started.elapsed().as_secs() > 30 {
            break false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    if !loaded {
        eprintln!("self-test: the clip did not load");
        return 2;
    }
    for helper in ["ffmpeg", "ffprobe"] {
        if !platform::tool(helper).arg("-version").output().is_ok_and(|o| o.status.success()) {
            eprintln!("self-test: {helper} is missing");
            return 3;
        }
    }
    if clipinfo::thumbnail(std::path::Path::new(clip)).is_none() {
        eprintln!("self-test: no picture from the clip");
        return 4;
    }
    println!("self-test passed");
    0
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_links_and_urls() {
        assert_eq!(super::argument("file:///tmp/My%20Film%20%231.mkv".into()), "/tmp/My Film #1.mkv");
        if cfg!(windows) {
            assert_eq!(super::argument("file:///C:/a.mp4".into()), "C:/a.mp4");
        }
        assert_eq!(super::argument("https://example.com/a.mp4".into()), "https://example.com/a.mp4");
        assert!(std::path::Path::new(&super::argument("a.mkv".into())).is_absolute());
        assert_eq!(super::percent_decode("100%"), "100%");
    }
}
