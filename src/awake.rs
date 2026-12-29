//! Keeps the screen from blanking while a video plays, and the computer awake while copying.
//!
//! `gnome-session-inhibit` holds the lock for as long as `cat` runs, and `cat`
//! runs until its input closes, so the lock also goes away if the player dies.

#[cfg(unix)]
use std::process::{Child, Command, Stdio};

#[derive(Default)]
pub struct Awake {
    #[cfg(unix)]
    child: Option<Child>,
    #[cfg(unix)]
    failed: bool,
    #[cfg(windows)]
    held: bool,
    /// also stop the laptop from sleeping, while copying
    no_sleep: bool,
}

impl Awake {
    // `..Default::default()` cannot be used on a type that has a Drop
    fn blank() -> Self {
        Awake::default()
    }

    pub fn for_copying() -> Self {
        let mut awake = Self::blank();
        awake.no_sleep = true;
        awake
    }

    #[cfg(unix)]
    pub fn set(&mut self, on: bool) {
        if on && self.child.is_none() && !self.failed {
            match self.command().stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                Ok(child) => self.child = Some(child),
                Err(e) => {
                    eprintln!("lightplay: cannot stop the screen from blanking: {e}");
                    self.failed = true;
                }
            }
        } else if !on {
            if let Some(mut child) = self.child.take() {
                // on Linux `cat` ends when its input closes; `caffeinate` has to be told
                drop(child.stdin.take());
                if cfg!(target_os = "macos") {
                    let _ = child.kill();
                }
                let _ = child.wait();
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn command(&self) -> Command {
        let what: &[&str] = if self.no_sleep { &["--inhibit", "idle", "--inhibit", "suspend"] } else { &["--inhibit", "idle"] };
        let mut command = Command::new("gnome-session-inhibit");
        command
            .args(what)
            .args(["--app-id", "lightplay", "--reason", if self.no_sleep { "Copying footage" } else { "Playing video" }, "cat"]);
        command
    }

    #[cfg(target_os = "macos")]
    fn command(&self) -> Command {
        let mut command = Command::new("caffeinate");
        // -w: give up by itself if LightPlay dies
        command.args([if self.no_sleep { "-dis" } else { "-di" }, "-w", &std::process::id().to_string()]);
        command
    }

    #[cfg(windows)]
    pub fn set(&mut self, on: bool) {
        use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
        if on == self.held {
            return;
        }
        self.held = on;
        let screen = if self.no_sleep { 0 } else { ES_DISPLAY_REQUIRED };
        let need = if on { ES_SYSTEM_REQUIRED | screen } else { 0 };
        // SAFETY: only sets flags for this thread; both calls come from the window's thread
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | need) };
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.set(false);
    }
}
