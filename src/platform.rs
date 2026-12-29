//! The few things that differ between Linux, Windows and macOS.

#[cfg(windows)]
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Recording, the icon near the clock and choosing the default player are Linux only for now.
pub const LINUX_EXTRAS: bool = cfg!(target_os = "linux");

/// The single-file Linux package this program is running from, if it is.
pub fn package() -> Option<PathBuf> {
    from_env("APPIMAGE").filter(|p| cfg!(target_os = "linux") && p.is_file())
}

/// The file to start LightPlay with. Inside a package the program itself sits in a temporary folder.
#[cfg(target_os = "linux")]
pub fn app_path() -> Option<PathBuf> {
    package().or_else(|| std::env::current_exe().ok())
}

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn from_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// Where settings live.
pub fn config_dir() -> PathBuf {
    let system = if cfg!(windows) {
        from_env("APPDATA")
    } else if cfg!(target_os = "macos") {
        Some(home().join("Library/Application Support"))
    } else {
        None
    };
    from_env("XDG_CONFIG_HOME").or(system).unwrap_or_else(|| home().join(".config"))
}

/// Where the memory of copied clips lives.
pub fn data_dir() -> PathBuf {
    let system = if cfg!(windows) {
        from_env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        Some(home().join("Library/Application Support"))
    } else {
        None
    };
    from_env("XDG_DATA_HOME").or(system).unwrap_or_else(|| home().join(".local/share"))
}

/// A helper program: the copy shipped beside LightPlay if there is one, otherwise the system's.
pub fn tool(name: &str) -> Command {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(&file)));
    quiet(beside.filter(|p| p.is_file()).map_or_else(|| Command::new(name), Command::new))
}

/// Windows would otherwise flash a black window for every helper.
pub fn quiet(command: Command) -> Command {
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        let mut command = command;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        command
    };
    command
}

pub fn open_folder(folder: &Path) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = Command::new(program).arg(folder).spawn().map(|mut c| std::thread::spawn(move || c.wait()));
}

/// Open the folder a file is in, with the file picked out where the system can do that.
pub fn show_in_folder(file: &Path) {
    let file = file.to_path_buf();
    std::thread::spawn(move || {
        if cfg!(windows) {
            let mut pick = std::ffi::OsString::from("/select,");
            pick.push(&file);
            let _ = Command::new("explorer").arg(pick).status();
        } else if cfg!(target_os = "macos") {
            let _ = Command::new("open").arg("-R").arg(&file).status();
        } else {
            let asked = Command::new("gdbus")
                .args(["call", "--session", "--dest", "org.freedesktop.FileManager1", "--object-path",
                    "/org/freedesktop/FileManager1", "--method", "org.freedesktop.FileManager1.ShowItems"])
                .args([format!("['{}']", file_url(&file)), String::new()])
                .output();
            // no file manager that understands it: at least open the folder
            if !asked.is_ok_and(|o| o.status.success()) {
                if let Some(folder) = file.parent() {
                    let _ = Command::new("xdg-open").arg(folder).status();
                }
            }
        }
    });
}

fn file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for &byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            url.push(byte as char);
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_links_are_safe_to_quote() {
        assert_eq!(super::file_url(std::path::Path::new("/a b/it's #1.mp4")), "file:///a%20b/it%27s%20%231.mp4");
    }
}

#[cfg(windows)]
pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Open a file to read it from the card without changing its "last read" time, where that can be asked.
pub fn open_source(path: &Path) -> io::Result<File> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        if let Ok(file) = OpenOptions::new().read(true).custom_flags(libc::O_NOATIME).open(path) {
            return Ok(file);
        }
    }
    File::open(path)
}

/// Ask macOS not to keep what goes through this file in memory.
pub fn keep_out_of_memory(_file: &File) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: a flag on a descriptor we own
        if unsafe { libc::fcntl(_file.as_raw_fd(), libc::F_NOCACHE, 1) } == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Open a fresh copy so that reading it really reads the drive, not the memory.
/// Read it with a buffer aligned to 4096 bytes, in multiples of 4096.
pub fn open_from_disk(path: &Path) -> io::Result<File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        OpenOptions::new().read(true).custom_flags(0x2000_0000).open(path) // FILE_FLAG_NO_BUFFERING
    }
    #[cfg(unix)]
    {
        let file = OpenOptions::new().read(true).open(path)?;
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            // SAFETY: a plain advisory call on a file descriptor we own
            unsafe { libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
        }
        keep_out_of_memory(&file)?;
        Ok(file)
    }
}

/// Do two folders sit on the same drive? Only meaningful where drives are mounted into one tree.
pub fn drive_of(_path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(_path).ok().map(|m| m.dev())
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// How big the drive holding this folder is.
pub fn total_space(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        // SAFETY: statvfs only writes into the zeroed struct we pass
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        #[allow(clippy::unnecessary_cast)] // the field types differ between systems
        (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_blocks as u64 * s.f_frsize as u64)
    }
    #[cfg(windows)]
    {
        let mut total = 0u64;
        let name = wide(path);
        // SAFETY: the name is zero terminated and `total` outlives the call
        let ok = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(name.as_ptr(), std::ptr::null_mut(), &mut total, std::ptr::null_mut())
        };
        (ok != 0).then_some(total)
    }
}

pub fn free_space(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        // SAFETY: statvfs only writes into the zeroed struct we pass
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        #[allow(clippy::unnecessary_cast)] // the field types differ between systems
        (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
    }
    #[cfg(windows)]
    {
        let mut free = 0u64;
        let name = wide(path);
        // SAFETY: the name is zero terminated and `free` outlives the call
        let ok = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(name.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
        };
        (ok != 0).then_some(free)
    }
}

/// FAT32 drives cannot hold a file of 4 GB or more.
pub fn is_fat32(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        let Ok(c) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else { return false };
        // SAFETY: statfs only writes into the zeroed struct we pass
        let mut s: libc::statfs = unsafe { std::mem::zeroed() };
        unsafe { libc::statfs(c.as_ptr(), &mut s) == 0 && s.f_type == libc::MSDOS_SUPER_MAGIC }
    }
    #[cfg(target_os = "macos")]
    {
        let Ok(c) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else { return false };
        // SAFETY: as above; the type name is zero terminated
        unsafe {
            let mut s: libc::statfs = std::mem::zeroed();
            libc::statfs(c.as_ptr(), &mut s) == 0 && std::ffi::CStr::from_ptr(s.f_fstypename.as_ptr()).to_bytes() == b"msdos"
        }
    }
    #[cfg(windows)]
    {
        crate::card::volume(path).is_some_and(|v| v.filesystem.eq_ignore_ascii_case("FAT32"))
    }
}
