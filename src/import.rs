//! Copying a whole card and checking every copy. Nothing here ever writes to the card.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::time::UNIX_EPOCH;
use crate::platform::{self, open_source};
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

/// Last change, in seconds since 1970.
fn changed(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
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
                    mtime: changed(&m),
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

/// Recognises a clip on any card: its size, its time and pieces of its content.
pub fn fingerprint(item: &Item) -> io::Result<String> {
    const PIECE: u64 = 64 * 1024;
    let mut file = open_source(&item.path)?;
    let mut hash = blake3::Hasher::new();
    // the name too: two small files can be identical and still both need a copy
    if let Some(name) = item.path.file_name() {
        hash.update(name.as_encoded_bytes());
    }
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
        platform::data_dir().join("lightplay/copied.json")
    }

    /// Only true while the checked copy is still there, unchanged.
    pub fn has(&self, fingerprint: &str) -> bool {
        self.kept.get(fingerprint).is_some_and(|k| {
            std::fs::metadata(&k.copy).is_ok_and(|m| m.len() == k.size && changed(&m) == k.changed)
        })
    }

    fn remember(&mut self, fingerprint: String, copy: &Path) -> io::Result<()> {
        let m = std::fs::metadata(copy)?;
        self.kept.insert(fingerprint, Kept { copy: copy.to_path_buf(), size: m.len(), changed: changed(&m) });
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
    const CHUNK: usize = 4 << 20;
    let mut file = platform::open_from_disk(path)?;
    let mut hash = blake3::Hasher::new();
    // some ways of reading past the memory need the buffer to start on a 4096 boundary
    let mut space = vec![0; CHUNK + 4096];
    let start = space.as_ptr().align_offset(4096);
    let buffer = &mut space[start..start + CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        match file.read(buffer)? {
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
        platform::keep_out_of_memory(&to)?;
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
    held.try_lock().ok()?;
    Some(held)
}

/// Is the card still exactly what was listed: the same files, sizes and times?
fn unchanged(card: &Path, listed: &[Item]) -> bool {
    let (now, _) = scan(card);
    let mut listed: Vec<_> = listed.iter().map(|i| (&i.rel, i.size, i.mtime)).collect();
    listed.sort();
    now.iter().map(|i| (&i.rel, i.size, i.mtime)).eq(listed)
}

const CHANGED: &str = "The card changed since it was listed. Close this page and open it again.";

/// Copy every job. `listed` is everything seen on the card. `again` also copies clips that were copied before.
pub fn run(card: &Path, listed: &[Item], jobs: &[Job], memory: &mut Memory, again: bool, progress: &Progress) -> Report {
    let mut report = Report { total: jobs.len(), ..Report::default() };
    if !unchanged(card, listed) {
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
    if !report.stopped && !unchanged(card, listed) {
        report.failed.push(CHANGED.into());
    }
    report
}

pub use crate::platform::free_space;

/// Why this folder cannot take the copies, if it cannot.
pub fn refuse(card: &Path, destination: &Path, biggest: u64, total: u64) -> Option<String> {
    if !destination.is_dir() {
        return Some("That folder is not there. Is the drive plugged in?".into());
    }
    let device = platform::drive_of;
    let own_drive = card.parent().and_then(device) != device(card);
    let inside = destination.canonicalize().ok().zip(card.canonicalize().ok()).is_some_and(|(d, c)| d.starts_with(c));
    if inside || (own_drive && device(destination) == device(card)) {
        return Some("Choose a folder that is not on the card".into());
    }
    if biggest >= u32::MAX as u64 && platform::is_fat32(destination) {
        return Some("That drive is FAT32 and cannot hold files over 4 GB".into());
    }
    match free_space(destination) {
        Some(free) if free < total + (50 << 20) => Some(format!("Not enough space: {} needed, {} free", size(total), size(free))),
        _ => None,
    }
}

/// Decimal units, as printed on cards and shown by the file manager.
pub fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1_000_000_000 => format!("{:.1} GB", b as f64 / 1e9),
        b if b >= 1_000_000 => format!("{:.0} MB", b as f64 / 1e6),
        b => format!("{:.0} KB", b as f64 / 1e3),
    }
}

/// LightPlay is for video: clips and their small companion files. `all` adds everything else.
pub fn wanted(item: &Item, all: bool) -> bool {
    all || item.video || item.owner.is_some()
}

/// A still picture the camera took (not the little previews it keeps for its own clips).
pub fn is_photo(item: &Item) -> bool {
    const PHOTO: &[&str] = &["jpg", "jpeg", "heic", "png", "arw", "cr2", "cr3", "nef", "dng", "raf", "gpr", "orf", "rw2"];
    !item.video && item.owner.is_none() && !item.rel.starts_with("PRIVATE") && PHOTO.contains(&extension(&item.path).as_str())
}

/// What the card panel shows.
#[derive(Clone, Default, Debug)]
pub struct Summary {
    pub videos: usize,
    pub video_bytes: u64,
    pub photos: usize,
    pub total: u64,
    pub free: u64,
    pub camera: String,
}

/// "ILCE-6400" is what the file says; "Sony a6400" is what people call it.
fn friendly(model: &str) -> String {
    match model.strip_prefix("ILCE-") {
        Some(n) if n.len() == 4 && n.chars().all(|c| c.is_ascii_digit()) => format!("Sony a{n}"),
        Some(_) => format!("Sony {model}"),
        None => model.to_string(),
    }
}

/// Count what is on the card. Only the small XML beside a clip is opened.
pub fn summary(card: &Path) -> Summary {
    let (items, _) = scan(card);
    let mut found = Summary::default();
    // for tests: a pretend card folder would report the whole laptop drive
    let pretend = std::env::var("LIGHTPLAY_CARD_SIZE").ok().and_then(|t| {
        let (total, free) = t.split_once(',')?;
        Some((total.parse().ok()?, free.parse().ok()?))
    });
    (found.total, found.free) =
        pretend.unwrap_or_else(|| (platform::total_space(card).unwrap_or(0), platform::free_space(card).unwrap_or(0)));
    for item in &items {
        if item.video {
            found.videos += 1;
        }
        if wanted(item, false) {
            found.video_bytes += item.size;
        }
        if is_photo(item) {
            found.photos += 1;
        }
    }
    let mut models: Vec<String> = Vec::new();
    for xml in items.iter().filter(|i| i.owner.is_some() && extension(&i.path) == "xml" && i.size < 100_000).take(20) {
        let text = std::fs::read_to_string(&xml.path).unwrap_or_default();
        if let Some(model) = text.split("modelName=\"").nth(1).and_then(|t| t.split('"').next()) {
            let model = friendly(model);
            if !models.contains(&model) {
                models.push(model);
            }
        }
    }
    found.camera = models.join(", ");
    found
}

/// A folder name part without characters drives cannot store.
pub fn clean(text: &str) -> String {
    let safe: String = text.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    // Windows refuses names that end in a dot or a space
    safe.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(|c| c == '.' || c == ' ').to_string()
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

    fn listed(card: &Path) -> Vec<Item> {
        scan(card).0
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
        let report = run(&card, &listed(&card), &jobs(&card, &out), &mut memory, false, &Progress::default());
        assert!(report.all_safe() && report.copied == 5, "{report:?}");
        // two clips share a name: neither overwrites the other
        assert!(out.join("Not selected/C0001.MP4").exists() && out.join("Not selected/C0001 (2).MP4").exists());
        assert_eq!(snapshot(&card), before);
        let mut memory = Memory::load(base.join("memory.json"));
        let second = run(&card, &listed(&card), &jobs(&card, &base.join("other")), &mut memory, false, &Progress::default());
        assert_eq!((second.already, second.copied, second.all_safe()), (5, 0, true));
        // a copy that was deleted is not remembered as safe
        std::fs::remove_file(out.join("Not selected/C0001.MP4")).unwrap();
        let third = run(&card, &listed(&card), &jobs(&card, &base.join("third")), &mut memory, false, &Progress::default());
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
        let report = run(&card, &listed(&card), &jobs(&card, &base.join("out")), &mut memory, false, &progress);
        assert!(report.stopped && !report.all_safe());
        assert!(refuse(&card, &card.join("DCIM"), 0, 0).is_some());
        assert!(refuse(&card, &base.join("missing"), 0, 0).is_some());
        assert!(refuse(&card, &base, 0, 0).is_none());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn another_card_in_the_same_place_is_not_called_safe() {
        let (card, base) = fake("swap");
        let before = listed(&card);
        let chosen = jobs(&card, &base.join("out"));
        std::fs::write(card.join("DCIM/100/C0009.MP4"), b"a clip that was never listed").unwrap();
        let mut memory = Memory::load(base.join("memory.json"));
        let report = run(&card, &before, &chosen, &mut memory, false, &Progress::default());
        assert!(!report.all_safe() && report.copied == 0, "{report:?}");
        let first = lock(&base.join("copy.lock"));
        assert!(first.is_some() && lock(&base.join("copy.lock")).is_none(), "only one copy at a time");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn only_video_is_copied_and_the_card_check_still_passes() {
        let (card, base) = fake("video");
        std::fs::write(card.join("DCIM/101/DSC1.ARW"), b"a photo").unwrap();
        let all = listed(&card);
        let video: Vec<Job> = jobs(&card, &base.join("out")).into_iter().filter(|j| wanted(&j.item, false)).collect();
        let mut memory = Memory::load(base.join("memory.json"));
        let report = run(&card, &all, &video, &mut memory, false, &Progress::default());
        assert!(report.all_safe() && report.copied == 3, "two clips and one XML: {report:?}");
        assert_eq!(all.iter().filter(|i| is_photo(i)).count(), 2);
        // identical content under another name is still a different file
        std::fs::copy(card.join("DCIM/101/C0001.MP4"), card.join("DCIM/101/C0002.MP4")).unwrap();
        let mut twins = listed(&card).into_iter().filter(|i| i.rel.starts_with("DCIM/101") && i.video);
        let (mut one, mut two) = (twins.next().unwrap(), twins.next().unwrap());
        (one.mtime, two.mtime) = (1, 1);
        assert_ne!(fingerprint(&one).unwrap(), fingerprint(&two).unwrap());
        std::fs::remove_file(card.join("DCIM/101/C0002.MP4")).unwrap();
        let found = summary(&card);
        assert_eq!((found.videos, found.photos), (2, 2));
        assert!(!base.join("out/Not selected/DSC1.ARW").exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn folder_names() {
        assert_eq!(folder_name("2026-12-27", " client / event ", "Sony: A7"), "2026-12-27 - client event - Sony A7");
        assert_eq!(folder_name("2026-12-27", "", ".."), "2026-12-27");
    }
}
