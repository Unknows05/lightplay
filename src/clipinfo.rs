//! When a clip was recorded, how long it is, which camera, and a small picture.

use crate::import::Item;
use std::path::Path;
use crate::platform;
use chrono::{Local, NaiveDateTime, Offset, TimeZone};

pub const THUMB: [usize; 2] = [240, 135];

#[derive(Clone, Default, Debug)]
pub struct Info {
    /// "2026-12-27", on the camera's own clock
    pub date: String,
    pub time: String,
    pub seconds: f64,
    pub camera: String,
}

/// Seconds since 1970 to local (date, time).
pub fn local(epoch: i64) -> (String, String) {
    let time = Local.timestamp_opt(epoch, 0).single().unwrap_or_default();
    (time.format("%Y-%m-%d").to_string(), time.format("%H:%M").to_string())
}

fn utc_offset(epoch: i64) -> i64 {
    Local.timestamp_opt(epoch, 0).single().map_or(0, |t| t.offset().fix().local_minus_utc() as i64)
}

/// "2026-12-27T18:03:00..." as if it were UTC.
fn parse(text: &str) -> Option<i64> {
    let read = NaiveDateTime::parse_from_str(text.get(0..19)?, "%Y-%m-%dT%H:%M:%S").ok()?;
    Some(read.and_utc().timestamp())
}

fn wall(text: &str) -> Option<(String, String)> {
    parse(text)?;
    Some((text.get(0..10)?.to_string(), text.get(11..16)?.to_string()))
}

/// Pick the recording time. `with_zone` carries the camera's own clock and wins.
/// `marked_utc` is often really local time, so the file's own time decides which it is.
pub fn recorded(with_zone: Option<&str>, marked_utc: Option<&str>, file_time: i64, offset: i64) -> (String, String) {
    if let Some(found) = with_zone.filter(|t| !t.ends_with('Z')).and_then(wall) {
        return found;
    }
    match marked_utc.and_then(|t| Some((t, parse(t)?))) {
        Some((text, epoch)) => {
            if (epoch - offset - file_time).abs() < (epoch - file_time).abs() {
                wall(text).unwrap_or_else(|| local(file_time))
            } else {
                local(epoch)
            }
        }
        None => local(file_time),
    }
}

/// The value of name="..." inside Sony's XML beside the clip.
fn attribute<'a>(xml: &'a str, element: &str, name: &str) -> Option<&'a str> {
    let rest = &xml[xml.find(&format!("<{element} "))?..];
    let rest = &rest[..rest.find('>')?];
    let value = &rest[rest.find(&format!("{name}=\""))? + name.len() + 2..];
    value.get(..value.find('"')?)
}

pub fn read(item: &Item, sidecar: Option<&Path>) -> Info {
    let out = platform::tool("ffprobe")
        .args(["-v", "quiet", "-print_format", "json", "-show_entries", "format=duration:format_tags:stream_tags=handler_name"])
        .arg(&item.path)
        .output();
    let json: serde_json::Value = out.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or_default();
    let tags = &json["format"]["tags"];
    let tag = |keys: &[&str]| keys.iter().find_map(|k| tags[*k].as_str()).unwrap_or_default().to_string();
    let xml = sidecar.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();

    let apple = tag(&["com.apple.quicktime.creationdate"]);
    let sony = attribute(&xml, "CreationDate", "value").unwrap_or_default();
    let with_zone = [apple.as_str(), sony].into_iter().find(|t| !t.is_empty());
    let utc = tag(&["creation_time"]);
    let (date, time) = recorded(with_zone, Some(utc.as_str()), item.mtime, utc_offset(item.mtime));

    let mut camera = tag(&["com.apple.quicktime.model", "model"]);
    if camera.is_empty() {
        camera = attribute(&xml, "Device", "modelName").unwrap_or_default().to_string();
    }
    let gopro = json["streams"].as_array().is_some_and(|s| {
        s.iter().any(|s| s["tags"]["handler_name"].as_str().is_some_and(|h| h.contains("GoPro")))
    });
    if camera.is_empty() && gopro {
        camera = "GoPro".into();
    }
    let seconds = json["format"]["duration"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0);
    Info { date, time, seconds, camera }
}

/// Raw RGBA pixels of one frame, THUMB in size.
pub fn thumbnail(path: &Path) -> Option<Vec<u8>> {
    let [w, h] = THUMB;
    let filter = format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:-1:-1");
    // a second into a video, or its first frame; a still picture cannot be jumped into at all
    let still = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg"));
    let jumps: &[&[&str]] = if still { &[&[]] } else { &[&["-ss", "1"], &[]] };
    jumps.iter().find_map(|jump| {
        let out = platform::tool("ffmpeg")
            .args(["-v", "quiet", "-nostdin", "-threads", "1"])
            .args(*jump)
            .arg("-i")
            .arg(path)
            .args(["-frames:v", "1", "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .output()
            .ok()?;
        (out.stdout.len() == w * h * 4).then_some(out.stdout)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_clock_wins() {
        // iPhone and Sony write their zone: take the date as written
        assert_eq!(recorded(Some("2026-12-27T23:30:00+0700"), None, 0, 25200).0, "2026-12-27");
        // a camera that writes local time but calls it UTC
        let file = parse("2026-12-27T20:00:00").unwrap() - 25200;
        assert_eq!(recorded(None, Some("2026-12-27T20:00:00.000000Z"), file, 25200), ("2026-12-27".into(), "20:00".into()));
    }

    #[test]
    fn a_still_picture_gives_a_thumbnail() {
        let file = std::env::temp_dir().join(format!("lightplay-still-{}.jpg", std::process::id()));
        let made = platform::tool("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x180", "-frames:v", "1"])
            .arg(&file)
            .status();
        if !made.is_ok_and(|s| s.success()) {
            return; // no ffmpeg on this machine
        }
        assert_eq!(thumbnail(&file).map(|p| p.len()), Some(THUMB[0] * THUMB[1] * 4));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn reads_sony_xml() {
        let xml = r#"<NonRealTimeMeta><CreationDate value="2026-12-27T10:00:00+07:00"/><Device manufacturer="Sony" modelName="ILCE-7M3" serialNo="1"/></NonRealTimeMeta>"#;
        assert_eq!(attribute(xml, "Device", "modelName"), Some("ILCE-7M3"));
        assert_eq!(attribute(xml, "CreationDate", "value"), Some("2026-12-27T10:00:00+07:00"));
    }
}
