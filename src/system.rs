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
    pub fn apply_helper() {}
    pub fn set_hotkey(_keys: &str) -> Result<(), String> {
        Err("Hotkeys are only available on Linux for now".into())
    }
    pub fn installed() -> bool {
        true
    }
    pub fn install_package() -> std::io::Result<()> {
        Ok(())
    }
    pub fn remove_package() {}
    pub fn install_watcher() {}
}

#[cfg(target_os = "linux")]
mod linux {
    use crate::card::{self, Card};
    use crate::platform;
    use crate::record;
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

    /// The record button near the clock.
    struct Recorder {
        /// seconds recorded so far, while recording
        running: Option<u64>,
    }

    impl Recorder {
        fn press(&self) {
            if let Err(why) = record::toggle() {
                let _ = Command::new("notify-send").args(["-a", "LightPlay", "LightPlay", &why]).status();
            }
        }
    }

    /// A red square on a clear background, as alpha, red, green, blue bytes.
    fn stop_picture() -> ksni::Icon {
        let side = 22;
        let data = (0..side * side)
            .flat_map(|i| {
                let (x, y) = (i % side, i / side);
                if (4..18).contains(&x) && (4..18).contains(&y) { [255, 230, 60, 50] } else { [0; 4] }
            })
            .collect();
        ksni::Icon { width: side, height: side, data }
    }

    impl ksni::Tray for Recorder {
        fn id(&self) -> String {
            "lightplay-record".into()
        }
        fn title(&self) -> String {
            match self.running {
                Some(s) => format!("Recording {:02}:{:02}", s / 60, s % 60),
                None => "Record the screen".into(),
            }
        }
        fn icon_name(&self) -> String {
            if self.running.is_some() { String::new() } else { "media-record-symbolic".into() }
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            if self.running.is_some() { vec![stop_picture()] } else { Vec::new() }
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            self.press();
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::StandardItem;
            let label = match self.running {
                Some(_) => "Stop and save".to_string(),
                None => "Record whole screen".to_string(),
            };
            vec![
                StandardItem { label, activate: Box::new(|t: &mut Self| t.press()), ..Default::default() }.into(),
                StandardItem {
                    label: "Recording settings...".into(),
                    activate: Box::new(|_: &mut Self| {
                        if let Some(exe) = platform::app_path() {
                            if let Ok(mut child) = Command::new(exe).arg("--record-page").spawn() {
                                std::thread::spawn(move || child.wait());
                            }
                        }
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    fn space(card: &Card) -> String {
        let total = platform::total_space(&card.root).unwrap_or(0);
        let free = platform::free_space(&card.root).unwrap_or(0);
        format!("{} free of {}", crate::import::size(free), crate::import::size(total))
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
                StandardItem { label: space(&self.card), enabled: false, ..Default::default() }.into(),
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
        let mut button: Option<ksni::blocking::Handle<Recorder>> = None;
        for tick in 0u64.. {
            // read again each time, so switches in Settings work at once
            let settings = Settings::load();
            if settings.record_icon && button.is_none() {
                button = Recorder { running: None }.spawn().map_err(|e| eprintln!("lightplay: cannot show the record button: {e}")).ok();
            } else if !settings.record_icon {
                if let Some(handle) = button.take() {
                    handle.shutdown().wait();
                }
            }
            if let Some(handle) = &button {
                let running = record::active().map(|a| a.seconds() as u64);
                handle.update(|r: &mut Recorder| r.running = running);
            }
            if tick % 3 == 0 {
                let card = if settings.card_watch { card::cards().into_iter().next() } else { None };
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
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    const KEYS_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
    const OUR_KEY: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/lightplay-record/";

    fn gsettings(args: &[&str]) -> Result<String, String> {
        let out = Command::new("gsettings").args(args).output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    /// "['/a/', '/b/']" or "@as []" to its entries.
    fn list(text: &str) -> Vec<String> {
        text.split('\'').skip(1).step_by(2).map(str::to_string).collect()
    }

    /// gsettings reads a value as written text: wrap it so it is taken whole.
    fn quoted(text: &str) -> String {
        format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
    }

    /// The same keys are written in more than one way.
    fn plain(keys: &str) -> String {
        keys.to_lowercase().replace("<primary>", "<control>").replace("<ctrl>", "<control>")
    }

    /// Is some other shortcut already on these keys?
    fn taken(keys: &str) -> bool {
        let wanted = plain(keys);
        let used = |text: &str| list(text).iter().any(|k| plain(k) == wanted);
        let system = ["org.gnome.settings-daemon.plugins.media-keys", "org.gnome.shell.keybindings",
            "org.gnome.desktop.wm.keybindings", "org.gnome.mutter.keybindings"];
        if system.iter().any(|s| gsettings(&["list-recursively", s]).is_ok_and(|t| t.lines().any(used))) {
            return true;
        }
        list(&gsettings(&["get", KEYS_SCHEMA, "custom-keybindings"]).unwrap_or_default()).iter().filter(|p| *p != OUR_KEY).any(|path| {
            let entry = format!("{KEYS_SCHEMA}.custom-keybinding:{path}");
            gsettings(&["get", &entry, "binding"]).is_ok_and(|t| used(&t))
        })
    }

    /// Give GNOME the shortcut, or take it away (empty). Other shortcuts are left alone.
    pub fn set_hotkey(keys: &str) -> Result<(), String> {
        if !keys.is_empty() && taken(keys) {
            return Err("Those keys are already used by another shortcut".into());
        }
        let mut paths = list(&gsettings(&["get", KEYS_SCHEMA, "custom-keybindings"])?);
        paths.retain(|p| p != OUR_KEY);
        let entry = format!("{KEYS_SCHEMA}.custom-keybinding:{OUR_KEY}");
        if keys.is_empty() {
            for name in ["name", "command", "binding"] {
                let _ = gsettings(&["reset", &entry, name]);
            }
        } else {
            let kept = kept_package();
            let exe = if platform::package().is_some() && kept.is_file() { Some(kept) } else { platform::app_path() };
            let exe = exe.ok_or("Cannot find LightPlay")?;
            gsettings(&["set", &entry, "name", &quoted("LightPlay: start or stop recording")])?;
            gsettings(&["set", &entry, "command", &quoted(&format!("\"{}\" --record-toggle", exe.display()))])?;
            gsettings(&["set", &entry, "binding", &quoted(keys)])?;
            paths.push(OUR_KEY.to_string());
        }
        let value = format!("[{}]", paths.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", "));
        gsettings(&["set", KEYS_SCHEMA, "custom-keybindings", &value])?;
        let mut settings = Settings::load();
        settings.record_hotkey = keys.to_string();
        settings.save();
        Ok(())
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

    fn share() -> PathBuf {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share"))
    }

    fn menu_entry() -> PathBuf {
        share().join("applications/lightplay.desktop")
    }

    fn kept_package() -> PathBuf {
        home().join(".local/bin/LightPlay.AppImage")
    }

    /// Is LightPlay already among the applications?
    pub fn installed() -> bool {
        menu_entry().is_file()
    }

    /// Keep the downloaded file in a fixed place and list it among the applications.
    pub fn install_package() -> std::io::Result<()> {
        let source = platform::package().ok_or(std::io::ErrorKind::NotFound)?;
        let target = kept_package();
        let folder = |p: &std::path::Path| p.parent().map_or(Ok(()), std::fs::create_dir_all);
        folder(&target)?;
        if source != target {
            // under another name first: the old one may be running
            let fresh = target.with_extension("new");
            std::fs::copy(&source, &fresh)?;
            std::fs::rename(&fresh, &target)?;
        }
        let icons = share().join("icons/hicolor");
        let icon = icons.join("scalable/apps/lightplay.svg");
        folder(&icon)?;
        std::fs::write(&icon, include_bytes!("../assets/lightplay.svg"))?;
        if icons.join("icon-theme.cache").exists() {
            let _ = Command::new("gtk-update-icon-cache").args(["-q", "-f", "-t"]).arg(&icons).status();
        }
        let entry = menu_entry();
        folder(&entry)?;
        let types: String = TYPES.iter().map(|t| format!("{t};")).collect();
        std::fs::write(
            &entry,
            format!(
                "[Desktop Entry]\nType=Application\nName=LightPlay\nGenericName=Media Player\nExec=\"{}\" %F\n\
                 Icon=lightplay\nTerminal=false\nCategories=AudioVideo;Video;Player;\nStartupWMClass=lightplay\nMimeType={types}\n",
                target.display()
            ),
        )?;
        let _ = Command::new("update-desktop-database").arg(share().join("applications")).status();
        let settings = Settings::load();
        if settings.card_watch || settings.record_icon {
            start_watcher(&target);
        }
        Ok(())
    }

    /// Take LightPlay out of the applications again. Settings are kept.
    pub fn remove_package() {
        stop_watcher();
        if !Settings::load().record_hotkey.is_empty() {
            let _ = set_hotkey("");
        }
        for file in [autostart(), menu_entry(), share().join("icons/hicolor/scalable/apps/lightplay.svg"), kept_package()] {
            let _ = std::fs::remove_file(file);
        }
        let _ = Command::new("update-desktop-database").arg(share().join("applications")).status();
    }

    /// Make login start-up and the running helper match the switches in Settings.
    pub fn apply_helper() {
        stop_watcher();
        let settings = Settings::load();
        if !settings.card_watch && !settings.record_icon {
            let _ = std::fs::remove_file(autostart());
            return;
        }
        // a package should be started from its kept copy, not from wherever it was downloaded to
        let kept = kept_package();
        if let Some(exe) = if platform::package().is_some() && kept.is_file() { Some(kept) } else { platform::app_path() } {
            start_watcher(&exe);
        }
    }

    /// Start it now and at every login.
    fn start_watcher(exe: &std::path::Path) {
        stop_watcher();
        let file = autostart();
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=LightPlay helper\nExec=\"{}\" --watch-cards\nIcon=lightplay\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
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
        apply_helper();
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn shortcut_lists_and_spellings() {
            assert!(list("@as []").is_empty());
            assert_eq!(list("['/a/', '/b c/']"), ["/a/", "/b c/"]);
            assert_eq!(plain("<Primary><Alt>R"), plain("<Ctrl><alt>r"));
            assert_eq!(quoted("\"/a b/x\" --go it's"), "'\"/a b/x\" --go it\\'s'");
        }
    }
}
