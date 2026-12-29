//! Finding camera cards: a removable drive that has a camera's folders on it.

use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    pub root: PathBuf,
    pub name: String,
    /// the drive's own number, so another card in the same place is noticed
    pub id: String,
}

const CAMERA_FOLDERS: &[&str] = &["DCIM", "PRIVATE", "M4ROOT", "AVCHD", "CLIP", "XDROOT"];

pub fn looks_like_camera(root: &Path) -> bool {
    std::fs::read_dir(root).into_iter().flatten().flatten().any(|e| {
        e.path().is_dir() && CAMERA_FOLDERS.iter().any(|f| e.file_name().eq_ignore_ascii_case(f))
    })
}

fn name_of(root: &Path, label: Option<&str>) -> String {
    label
        .map(str::to_string)
        .filter(|l| !l.is_empty())
        .or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "card".into())
}

#[cfg(target_os = "linux")]
/// Every mounted removable drive listed by lsblk, including card readers on a dongle.
fn removable(nodes: &[serde_json::Value], parent: bool, out: &mut Vec<(PathBuf, Option<String>, String)>) {
    for node in nodes {
        let yes = |key: &str| node[key].as_bool() == Some(true);
        let here = parent
            || yes("hotplug")
            || yes("rm")
            || node["tran"].as_str() == Some("usb")
            // built-in SD slots often do not call themselves removable
            || node["name"].as_str().is_some_and(|n| n.starts_with("mmcblk"));
        if here {
            for point in node["mountpoints"].as_array().into_iter().flatten().filter_map(|p| p.as_str()) {
                if point != "/" && !point.starts_with("/boot") && point.starts_with('/') {
                    out.push((point.into(), node["label"].as_str().map(str::to_string), node["uuid"].as_str().unwrap_or_default().to_string()));
                }
            }
        }
        if let Some(children) = node["children"].as_array() {
            removable(children, here, out);
        }
    }
}

pub fn cards() -> Vec<Card> {
    // For tests: pretend these folders are cards.
    if let Some(list) = std::env::var_os("LIGHTPLAY_CARDS") {
        return std::env::split_paths(&list)
            .filter(|p| looks_like_camera(p))
            .map(|root| Card { name: name_of(&root, None), root, id: String::new() })
            .collect();
    }
    system_cards()
}

#[cfg(target_os = "linux")]
fn system_cards() -> Vec<Card> {
    let Ok(out) = std::process::Command::new("lsblk").args(["-J", "-o", "NAME,HOTPLUG,RM,TRAN,MOUNTPOINTS,LABEL,UUID"]).output()
    else {
        return Vec::new();
    };
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    let mut drives = Vec::new();
    removable(json["blockdevices"].as_array().map(Vec::as_slice).unwrap_or_default(), false, &mut drives);
    drives
        .into_iter()
        .filter(|(root, ..)| looks_like_camera(root))
        .map(|(root, label, id)| Card { name: name_of(&root, label.as_deref()), root, id })
        .collect()
}

#[cfg(target_os = "macos")]
fn system_cards() -> Vec<Card> {
    std::fs::read_dir("/Volumes")
        .into_iter()
        .flatten()
        .flatten()
        // the startup drive is listed as a link
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|root| looks_like_camera(root))
        .map(|root| {
            let info = std::process::Command::new("diskutil").arg("info").arg(&root).output();
            let text = info.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
            let id = text.lines().find_map(|l| l.trim().strip_prefix("Volume UUID:")).unwrap_or_default().trim().to_string();
            Card { name: name_of(&root, None), root, id }
        })
        .collect()
}

/// What Windows knows about the drive a path is on.
#[cfg(windows)]
pub struct Volume {
    pub label: String,
    pub serial: u32,
    pub filesystem: String,
}

#[cfg(windows)]
pub fn volume(path: &Path) -> Option<Volume> {
    let root = path.components().take(2).collect::<PathBuf>();
    let name = crate::platform::wide(&root);
    let (mut label, mut filesystem, mut serial) = ([0u16; 261], [0u16; 261], 0u32);
    // SAFETY: every buffer is passed with its true length and outlives the call
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW(
            name.as_ptr(), label.as_mut_ptr(), label.len() as u32, &mut serial,
            std::ptr::null_mut(), std::ptr::null_mut(), filesystem.as_mut_ptr(), filesystem.len() as u32)
    };
    let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(0)]);
    (ok != 0).then(|| Volume { label: text(&label), serial, filesystem: text(&filesystem) })
}

#[cfg(windows)]
fn system_cards() -> Vec<Card> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const REMOVABLE: u32 = 2;
    // SAFETY: takes no arguments
    let present = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| present & (1 << i) != 0)
        .map(|i| PathBuf::from(format!("{}:\\", (b'A' + i) as char)))
        // SAFETY: the name is zero terminated
        .filter(|root| unsafe { GetDriveTypeW(crate::platform::wide(root).as_ptr()) } == REMOVABLE)
        .filter(|root| looks_like_camera(root))
        .map(|root| {
            let found = volume(&root);
            let label = found.as_ref().map(|v| v.label.clone());
            let id = found.map(|v| format!("{:08X}", v.serial)).unwrap_or_default();
            Card { name: name_of(&root, label.as_deref()), root, id }
        })
        .collect()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn finds_drives_behind_a_reader() {
        let json = serde_json::json!([
            {"name":"nvme0n1","hotplug":false,"rm":false,"tran":"nvme","mountpoints":[null],
             "children":[{"name":"nvme0n1p2","hotplug":false,"rm":false,"mountpoints":["/"]}]},
            {"name":"sda","hotplug":true,"rm":true,"tran":"usb","mountpoints":[null],
             "children":[{"name":"sda1","hotplug":true,"rm":true,"label":"SONY","mountpoints":["/media/u/SONY"]}]},
            {"name":"mmcblk0","hotplug":false,"rm":false,"mountpoints":[],
             "children":[{"name":"mmcblk0p1","hotplug":false,"rm":false,"mountpoints":["/media/u/SD"]}]}
        ]);
        let mut found = Vec::new();
        removable(json.as_array().unwrap(), false, &mut found);
        let roots: Vec<_> = found.iter().map(|f| f.0.to_str().unwrap()).collect();
        assert_eq!(roots, ["/media/u/SONY", "/media/u/SD"]);
    }
}
