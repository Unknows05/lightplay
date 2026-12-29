//! Copying a whole card and checking every copy. Nothing here ever writes to the card.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const VIDEO: &[&str] = &["mp4", "mov", "mts", "m2ts", "mxf", "avi", "mkv", "m4v", "3gp", "insv", "braw", "r3d", "webm"];
/// Files a computer leaves behind; they are not footage.
const JUNK: &[&str] = &["System Volume Information", "$RECYCLE.BIN", ".Spotlight-V100", ".fseventsd", ".Trashes", ".DS_Store"];

#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    /// place on the card, kept for files that are not videos
    pub rel: PathBuf,
    pub size: u64,
    pub mtime: i64,
    pub video: bool,
    /// for a small companion file (XML, THM, SRT): the index of its video
    pub owner: Option<usize>,
}

fn is_junk(name: &str) -> bool {
    name.starts_with("._") || name.starts_with(".Trash") || JUNK.iter().any(|j| name.eq_ignore_ascii_case(j))
}

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Every file on the card, and what could not be read.
pub fn scan(root: &Path) -> (Vec<Item>, Vec<String>) {
    let (mut items, mut problems) = (Vec::new(), Vec::new());
    let mut folders = vec![root.to_path_buf()];
    while let Some(dir) = folders.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                problems.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                problems.push(format!("{}: could not list everything", dir.display()));
                continue;
            };
            if is_junk(&entry.file_name().to_string_lossy()) {
                continue;
            }
            let path = entry.path();
            match entry.metadata() {
                Ok(m) if m.is_dir() => folders.push(path),
                Ok(m) if m.is_file() => items.push(Item {
                    rel: path.strip_prefix(root).unwrap_or(&path).to_path_buf(),
                    size: m.len(),
                    mtime: m.mtime(),
                    video: VIDEO.contains(&extension(&path).as_str()) && m.len() > 0,
                    owner: None,
                    path,
                }),
                // links are not something a camera writes
                Ok(_) => problems.push(format!("{}: not a normal file", path.display())),
                Err(e) => problems.push(format!("{}: {e}", path.display())),
            }
        }
    }
    items.sort_by(|a, b| a.rel.cmp(&b.rel));
    link_companions(&mut items);
    (items, problems)
}

/// C0001.MP4 owns C0001.SRT, C0001.THM and Sony's C0001M01.XML beside it.
fn link_companions(items: &mut [Item]) {
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_uppercase()).unwrap_or_default();
    let videos: HashMap<(PathBuf, String), usize> = items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.video)
        .map(|(n, i)| ((i.path.parent().unwrap_or(Path::new("")).to_path_buf(), stem(&i.path)), n))
        .collect();
    for item in items.iter_mut() {
        if item.video || !["xml", "thm", "lrf", "lrv", "srt"].contains(&extension(&item.path).as_str()) {
            continue;
        }
        let dir = item.path.parent().unwrap_or(Path::new("")).to_path_buf();
        let name = stem(&item.path);
        let trimmed = name.strip_suffix("M01").unwrap_or(&name).to_string();
        item.owner = videos.get(&(dir.clone(), name)).or_else(|| videos.get(&(dir, trimmed))).copied();
    }
}

/// Open for reading without even touching the card's "last read" time.
fn open_source(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).custom_flags(libc::O_NOATIME).open(path).or_else(|_| File::open(path))
}

/// Recognises a clip on any card: its size, its time and pieces of its content.
pub fn fingerprint(item: &Item) -> io::Result<String> {
    const PIECE: u64 = 64 * 1024;
    let mut file = open_source(&item.path)?;
    let mut hash = blake3::Hasher::new();
    hash.update(&item.size.to_le_bytes());
    hash.update(&item.mtime.to_le_bytes());
    let mut buffer = vec![0; PIECE as usize];
    for start in [0, item.size / 2, item.size.saturating_sub(PIECE)] {
        file.seek(SeekFrom::Start(start))?;
        let mut filled = 0;
        while filled < buffer.len() {
            match file.read(&mut buffer[filled..])? {
                0 => break,
                n => filled += n,
            }
        }
        hash.update(&buffer[..filled]);
    }
    Ok(hash.finalize().to_hex().to_string())
}

#[derive(Serialize, Deserialize, Clone)]
struct Kept {
    copy: PathBuf,
    size: u64,
    changed: i64,
}

/// Which clips have been copied and checked before.
#[derive(Default)]
pub struct Memory {
    file: PathBuf,
    kept: HashMap<String, Kept>,
}

impl Memory {
    pub fn load(file: PathBuf) -> Self {
        let kept = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Memory { file, kept }
    }

    pub fn default_file() -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| crate::settings::home().join(".local/share"));
        base.join("lightplay/copied.json")
    }

    /// Only true while the checked copy is still there, unchanged.
    pub fn has(&self, fingerprint: &str) -> bool {
        self.kept.get(fingerprint).is_some_and(|k| {
            std::fs::metadata(&k.copy).is_ok_and(|m| m.len() == k.size && m.mtime() == k.changed)
        })
    }

    fn remember(&mut self, fingerprint: String, copy: &Path) -> io::Result<()> {
        let m = std::fs::metadata(copy)?;
        self.kept.insert(fingerprint, Kept { copy: copy.to_path_buf(), size: m.len(), changed: m.mtime() });
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temporary = self.file.with_extension("tmp");
        std::fs::write(&temporary, serde_json::to_vec(&self.kept)?)?;
        std::fs::rename(temporary, &self.file)
    }
}

/// One file to copy: which item, and into which footage folder.
pub struct Job {
    pub item: Item,
    pub folder: PathBuf,
    /// "Selected", "Not selected", "Other files/..." or nothing
    pub sub: PathBuf,
}

#[derive(Default)]
pub struct Progress {
    pub done_bytes: AtomicU64,
    pub done_files: AtomicU64,
    pub cancel: AtomicBool,
}

#[derive(Default, Debug)]
pub struct Report {
    pub copied: usize,
    pub already: usize,
    pub total: usize,
    pub failed: Vec<String>,
    pub stopped: bool,
}

impl Report {
    pub fn all_safe(&self) -> bool {
        !self.stopped && self.failed.is_empty() && self.copied + self.already == self.total
    }
}

fn free_name(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| path.with_file_name(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap()
}

/// Read the whole file from the disk itself, not from the copy still held in memory.
fn hash_from_disk(path: &Path, cancel: &AtomicBool) -> io::Result<blake3::Hash> {
    let mut file = File::open(path)?;
    // SAFETY: a plain advisory call on a file descriptor we own
    unsafe { libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
    let mut hash = blake3::Hasher::new();
    let mut buffer = vec![0; 4 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        match file.read(&mut buffer)? {
            0 => return Ok(hash.finalize()),
            n => hash.update(&buffer[..n]),
        };
    }
}

/// Copy to a temporary name, read it back, and only then give it its real name.
pub fn copy_checked(source: &Path, target: &Path, progress: &Progress, tamper: &dyn Fn(&Path)) -> io::Result<()> {
    let part = PathBuf::from(format!("{}.lightplay-part", target.display()));
    let result = (|| {
        let mut from = open_source(source)?;
        let mut to = File::create(&part)?;
        let mut hash = blake3::Hasher::new();
        let mut buffer = vec![0; 4 << 20];
        loop {
            if progress.cancel.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let n = from.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
            to.write_all(&buffer[..n])?;
            progress.done_bytes.fetch_add(n as u64, Ordering::Relaxed);
        }
        to.sync_all()?;
        if let Ok(time) = from.metadata().and_then(|m| m.modified()) {
            let _ = to.set_modified(time);
            let _ = to.sync_all();
        }
        drop(to);
        tamper(&part);
        if hash_from_disk(&part, &progress.cancel)? != hash.finalize() {
            return Err(io::Error::other("the copy does not match the card"));
        }
        std::fs::rename(&part, target)?;
        // make sure the new name is on the disk too (some drives cannot do this)
        if let Some(dir) = target.parent() {
            let _ = File::open(dir).and_then(|d| d.sync_all());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// One copy at a time, even with two windows open. Held as long as the file is.
pub fn lock(file: &Path) -> Option<File> {
    std::fs::create_dir_all(file.parent()?).ok()?;
    let held = OpenOptions::new().write(true).create(true).truncate(false).open(file).ok()?;
    // SAFETY: flock on a descriptor we own
    (unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0).then_some(held)
}

/// Is the card still exactly what was listed: the same files, sizes and times?
fn unchanged(card: &Path, jobs: &[Job]) -> bool {
    let (now, _) = scan(card);
    let mut listed: Vec<_> = jobs.iter().map(|j| (&j.item.rel, j.item.size, j.item.mtime)).collect();
    listed.sort();
    now.iter().map(|i| (&i.rel, i.size, i.mtime)).eq(listed)
}

const CHANGED: &str = "The card changed since it was listed. Close this page and open it again.";

/// Copy every job. `again` also copies clips that were copied before.
pub fn run(card: &Path, jobs: &[Job], memory: &mut Memory, again: bool, progress: &Progress) -> Report {
    let mut report = Report { total: jobs.len(), ..Report::default() };
    if !unchanged(card, jobs) {
        report.failed.push(CHANGED.into());
        return report;
    }
    for job in jobs {
        if progress.cancel.load(Ordering::Relaxed) {
            report.stopped = true;
            break;
        }
        let name = job.item.rel.display().to_string();
        let result = (|| -> io::Result<bool> {
            let print = fingerprint(&job.item)?;
            if !again && memory.has(&print) {
                progress.done_bytes.fetch_add(job.item.size, Ordering::Relaxed);
                return Ok(false);
            }
            let dir = job.folder.join(&job.sub);
            std::fs::create_dir_all(&dir)?;
            let file = job.item.path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
            let target = free_name(dir.join(file));
            let before = progress.done_bytes.load(Ordering::Relaxed);
            let mut outcome = copy_checked(&job.item.path, &target, progress, &|_| ());
            if matches!(&outcome, Err(e) if e.kind() == io::ErrorKind::Other) {
                progress.done_bytes.store(before, Ordering::Relaxed);
                outcome = copy_checked(&job.item.path, &target, progress, &|_| ()); // one more try
            }
            outcome?;
            memory.remember(print, &target)?;
            Ok(true)
        })();
        match result {
            Ok(true) => report.copied += 1,
            Ok(false) => report.already += 1,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                report.stopped = true;
                break;
            }
            Err(e) => {
                report.failed.push(format!("{name}: {e}"));
                if !card.exists() {
                    report.failed.push("The card was removed".into());
                    break;
                }
                if e.kind() == io::ErrorKind::StorageFull {
                    report.failed.push("The drive is full".into());
                    break;
                }
            }
        }
        progress.done_files.fetch_add(1, Ordering::Relaxed);
    }
    if !report.stopped && !unchanged(card, jobs) {
        report.failed.push(CHANGED.into());
    }
    report
}

pub fn free_space(path: &Path) -> Option<u64> {
    let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    // SAFETY: statvfs only writes into the zeroed struct we pass
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail * s.f_frsize)
}

/// Why this folder cannot take the copies, if it cannot.
pub fn refuse(card: &Path, destination: &Path, biggest: u64, total: u64) -> Option<String> {
    if !destination.is_dir() {
        return Some("That folder is not there. Is the drive plugged in?".into());
    }
    let device = |p: &Path| std::fs::metadata(p).map(|m| m.dev()).ok();
    let own_drive = card.parent().and_then(device) != device(card);
    let inside = destination.canonicalize().ok().zip(card.canonicalize().ok()).is_some_and(|(d, c)| d.starts_with(c));
    if inside || (own_drive && device(destination) == device(card)) {
        return Some("Choose a folder that is not on the card".into());
    }
    if let Ok(c) = std::ffi::CString::new(destination.as_os_str().as_encoded_bytes()) {
        // SAFETY: statfs only writes into the zeroed struct we pass
        let mut s: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut s) } == 0 && s.f_type == libc::MSDOS_SUPER_MAGIC && biggest >= u32::MAX as u64 {
            return Some("That drive is FAT32 and cannot hold files over 4 GB".into());
        }
    }
    match free_space(destination) {
        Some(free) if free < total + (50 << 20) => Some(format!("Not enough space: {} needed, {} free", size(total), size(free))),
        _ => None,
    }
}

pub fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.0} MB", b as f64 / (1 << 20) as f64),
        b => format!("{:.0} KB", b as f64 / 1024.0),
    }
}

/// A folder name part without characters drives cannot store.
pub fn clean(text: &str) -> String {
    let safe: String = text.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    safe.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches('.').to_string()
}

pub fn folder_name(date: &str, project: &str, camera: &str) -> String {
    [date, project, camera].iter().map(|p| clean(p)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" - ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(name: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("lightplay-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let card = base.join("card");
        for (file, size) in [("DCIM/100/C0001.MP4", 9 << 20), ("DCIM/100/C0001M01.XML", 300), ("DCIM/101/C0001.MP4", 5000),
            ("DCIM/101/IMG.JPG", 4000), ("MISC/strange.dat", 0), ("DCIM/100/._C0001.MP4", 10)]
        {
            let path = card.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let bytes: Vec<u8> = (0..size).map(|i| (i % 251) as u8 ^ file.len() as u8).collect();
            std::fs::write(path, bytes).unwrap();
        }
        (card, base)
    }

    fn snapshot(card: &Path) -> Vec<(PathBuf, blake3::Hash, i64)> {
        let mut all: Vec<_> = scan(card).0.into_iter()
            .map(|i| (i.rel.clone(), blake3::hash(&std::fs::read(&i.path).unwrap()), i.mtime)).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    fn jobs(card: &Path, out: &Path) -> Vec<Job> {
        scan(card).0.into_iter().map(|item| Job { item, folder: out.to_path_buf(), sub: "Not selected".into() }).collect()
    }

    #[test]
    fn copies_everything_once_and_leaves_the_card_alone() {
        let (card, base) = fake("all");
        let before = snapshot(&card);
        let (items, problems) = scan(&card);
        assert_eq!((items.len(), problems.len()), (5, 0), "every file but the computer's leftover");
        assert!(items.iter().any(|i| i.rel.ends_with("C0001M01.XML") && i.owner.is_some()));
        let out = base.join("out");
        let mut memory = Memory::load(base.join("memory.json"));
        let report = run(&card, &jobs(&card, &out), &mut memory, false, &Progress::default());
        assert!(report.all_safe() && report.copied == 5, "{report:?}");
        // two clips share a name: neither overwrites the other
        assert!(out.join("Not selected/C0001.MP4").exists() && out.join("Not selected/C0001 (2).MP4").exists());
        assert_eq!(snapshot(&card), before);
        let mut memory = Memory::load(base.join("memory.json"));
        let second = run(&card, &jobs(&card, &base.join("other")), &mut memory, false, &Progress::default());
        assert_eq!((second.already, second.copied, second.all_safe()), (5, 0, true));
        // a copy that was deleted is not remembered as safe
        std::fs::remove_file(out.join("Not selected/C0001.MP4")).unwrap();
        let third = run(&card, &jobs(&card, &base.join("third")), &mut memory, false, &Progress::default());
        assert_eq!((third.already, third.copied), (4, 1));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_damaged_copy_is_caught_and_removed() {
        let (card, base) = fake("damaged");
        let target = base.join("copy.mp4");
        let damage = |p: &Path| {
            let mut f = OpenOptions::new().write(true).open(p).unwrap();
            f.seek(SeekFrom::Start(100)).unwrap();
            f.write_all(b"broken").unwrap();
        };
        let result = copy_checked(&card.join("DCIM/100/C0001.MP4"), &target, &Progress::default(), &damage);
        assert!(result.is_err() && !target.exists());
        assert_eq!(std::fs::read_dir(&base).unwrap().count(), 1, "no leftover part file");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn stopping_is_reported_and_card_folder_is_refused() {
        let (card, base) = fake("stop");
        let progress = Progress::default();
        progress.cancel.store(true, Ordering::Relaxed);
        let mut memory = Memory::load(base.join("memory.json"));
        let report = run(&card, &jobs(&card, &base.join("out")), &mut memory, false, &progress);
        assert!(report.stopped && !report.all_safe());
        assert!(refuse(&card, &card.join("DCIM"), 0, 0).is_some());
        assert!(refuse(&card, &base.join("missing"), 0, 0).is_some());
        assert!(refuse(&card, &base, 0, 0).is_none());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn another_card_in_the_same_place_is_not_called_safe() {
        let (card, base) = fake("swap");
        let listed = jobs(&card, &base.join("out"));
        std::fs::write(card.join("DCIM/100/C0009.MP4"), b"a clip that was never listed").unwrap();
        let mut memory = Memory::load(base.join("memory.json"));
        let report = run(&card, &listed, &mut memory, false, &Progress::default());
        assert!(!report.all_safe() && report.copied == 0, "{report:?}");
        let first = lock(&base.join("copy.lock"));
        assert!(first.is_some() && lock(&base.join("copy.lock")).is_none(), "only one copy at a time");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn folder_names() {
        assert_eq!(folder_name("2026-12-27", " Rina / wedding ", "Sony: A7"), "2026-12-27 - Rina wedding - Sony A7");
        assert_eq!(folder_name("2026-12-27", "", ".."), "2026-12-27");
    }
}
