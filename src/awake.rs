//! Keeps the screen from blanking while a video plays.
//!
//! `gnome-session-inhibit` holds the lock for as long as `cat` runs, and `cat`
//! runs until its input closes, so the lock also goes away if the player dies.

use std::process::{Child, Command, Stdio};

#[derive(Default)]
pub struct Awake {
    child: Option<Child>,
    failed: bool,
    /// also stop the laptop from sleeping, while copying
    no_sleep: bool,
}

impl Awake {
    pub fn for_copying() -> Self {
        let mut awake = Awake::default();
        awake.no_sleep = true;
        awake
    }

    pub fn set(&mut self, on: bool) {
        if on && self.child.is_none() && !self.failed {
            let what: &[&str] = if self.no_sleep { &["--inhibit", "idle", "--inhibit", "suspend"] } else { &["--inhibit", "idle"] };
            let spawned = Command::new("gnome-session-inhibit")
                .args(what)
                .args(["--app-id", "lightplay", "--reason", if self.no_sleep { "Copying footage" } else { "Playing video" }, "cat"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            match spawned {
                Ok(child) => self.child = Some(child),
                Err(e) => {
                    eprintln!("lightplay: cannot stop the screen from blanking: {e}");
                    self.failed = true;
                }
            }
        } else if !on {
            if let Some(mut child) = self.child.take() {
                drop(child.stdin.take());
                let _ = child.wait();
            }
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.set(false);
    }
}
