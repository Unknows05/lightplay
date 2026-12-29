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

#[cfg(test)]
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
