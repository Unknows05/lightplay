//! The small icon near the clock, starting it at login, and being the default player.
//! Linux only; elsewhere these do nothing.

#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(target_os = "linux"))]
pub use elsewhere::*;

#[cfg(not(target_os = "linux"))]
mod elsewhere {
    pub fn make_default_player() -> bool {
        false
    }
    pub fn is_default_player() -> bool {
        false
    }
    pub fn watch() {}
    pub fn apply_watcher(_on: bool) {}
    pub fn install_watcher() {}
}

#[cfg(target_os = "linux")]
mod linux {
    use crate::card::{self, Card};
    use crate::settings::{home, Settings};
    use ksni::blocking::TrayMethods;
    use std::io::{Read, Seek, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    const TYPES: &[&str] = &[
        "video/mp4", "video/x-matroska", "video/webm", "video/x-msvideo", "video/quicktime", "video/mpeg", "video/x-flv",
        "video/x-ms-wmv", "video/3gpp", "video/ogg", "video/mp2t",
    ];

    pub fn make_default_player() -> bool {
        Command::new("xdg-mime").args(["default", "lightplay.desktop"]).args(TYPES).status().is_ok_and(|s| s.success())
    }

    /// Does the desktop already open videos with LightPlay? `gio` answers the way the file manager does.
    pub fn is_default_player() -> bool {
        Command::new("gio")
            .args(["mime", "video/mp4"])
            .env("LC_ALL", "C")
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().next().is_some_and(|l| l.ends_with("lightplay.desktop")))
    }

    fn config() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"))
    }

    fn lock_file() -> PathBuf {
        std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("lightplay-cards.lock")
    }

    fn autostart() -> PathBuf {
        config().join("autostart/lightplay-cards.desktop")
    }

    struct Tray {
        card: Card,
    }

    impl Tray {
        fn show(&self) {
            if let Ok(exe) = std::env::current_exe() {
                if let Ok(mut child) = Command::new(exe).arg("--footage").spawn() {
                    std::thread::spawn(move || child.wait());
                }
            }
        }
    }

    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            "lightplay-cards".into()
        }
        fn title(&self) -> String {
            format!("Camera card: {}", self.card.name)
        }
        fn icon_name(&self) -> String {
            "camera-photo-symbolic".into()
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            self.show();
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::StandardItem;
            vec![
                StandardItem { label: format!("Card found: {}", self.card.name), enabled: false, ..Default::default() }.into(),
                StandardItem { label: "Show footage".into(), activate: Box::new(|t: &mut Self| t.show()), ..Default::default() }.into(),
            ]
        }
    }

    /// `lightplay --watch-cards`: no window, only the icon while a card is in.
    pub fn watch() {
        let Ok(mut lock) = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(lock_file()) else {
            return;
        };
        // SAFETY: flock on a descriptor we own; it is released when this process ends
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return; // already watching
        }
        let _ = lock.set_len(0);
        let _ = write!(lock, "{}", std::process::id());
        let mut shown: Option<(Card, ksni::blocking::Handle<Tray>)> = None;
        loop {
            let card = card::cards().into_iter().next();
            if shown.as_ref().map(|s| &s.0) != card.as_ref() {
                if let Some((_, handle)) = shown.take() {
                    handle.shutdown().wait();
                }
                if let Some(card) = card {
                    match (Tray { card: card.clone() }).spawn() {
                        Ok(handle) => shown = Some((card, handle)),
                        Err(e) => eprintln!("lightplay: cannot show the card icon: {e}"),
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    }

    fn stop_watcher() {
        let Ok(mut lock) = std::fs::File::open(lock_file()) else { return };
        // the lock is free: nobody is watching, so the number inside is stale
        // SAFETY: flock on a descriptor we own
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return;
        }
        let mut text = String::new();
        let _ = lock.rewind();
        if lock.read_to_string(&mut text).is_ok() {
            if let Ok(pid) = text.trim().parse::<i32>() {
                if pid > 1 {
                    // SAFETY: asks our own watcher, which holds the lock, to end
                    unsafe { libc::kill(pid, libc::SIGTERM) };
                }
            }
        }
        std::thread::sleep(Duration::from_millis(400));
    }

    /// Make login start-up and the running watcher match the setting.
    pub fn apply_watcher(on: bool) {
        stop_watcher();
        let file = autostart();
        if !on {
            let _ = std::fs::remove_file(file);
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=LightPlay card watcher\nExec=\"{}\" --watch-cards\nIcon=lightplay\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, entry);
        let _ = Command::new(exe).arg("--watch-cards").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn();
    }

    /// Used by the installer.
    pub fn install_watcher() {
        apply_watcher(Settings::load().card_watch);
    }
}
