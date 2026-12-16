use lyra_api::model::{Song, SongRights};

use crate::error::{Error, Result};

const QUALITY_FALLBACK: &[&str] = &["flac", "320", "128"];

const REPLACEMENT_DRIFT_MS: u64 = 8_000;

pub(crate) fn pick_quality(rights: &SongRights, requested: &str) -> Result<String> {
    let preferred = if requested.is_empty() { "flac" } else { requested };
    if rights.quality(preferred).is_some_and(|q| q.obtainable) {
        return Ok(preferred.to_owned());
    }
    for candidate in QUALITY_FALLBACK {
        if rights.quality(candidate).is_some_and(|q| q.obtainable) {
            return Ok((*candidate).to_owned());
        }
    }
    if !rights.best_free_quality.is_empty() {
        return Ok(rights.best_free_quality.clone());
    }
    Err(Error::NoPlayableQuality {
        requested: preferred.to_owned(),
        available: rights.free_qualities.clone(),
    })
}

pub(crate) fn is_replacement(original: &Song, candidate: &Song) -> bool {
    if candidate.hash.is_empty() || candidate.hash.eq_ignore_ascii_case(&original.hash) {
        return false;
    }
    let want = squash(&original.name);
    let got = squash(&candidate.name);
    if want.chars().count() < 2 || got.is_empty() {
        return false;
    }
    let core_matches = core_title(&got) == core_title(&want);
    if !(got.contains(&want) || want.contains(&got) || core_matches) {
        return false;
    }
    match (original.duration_ms, candidate.duration_ms) {
        (a, b) if a > 1_000 && b > 1_000 => a.abs_diff(b) <= REPLACEMENT_DRIFT_MS,
        _ => core_matches,
    }
}

pub(crate) fn squash(name: &str) -> String {
    name.chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn core_title(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut depth = 0_u32;
    for ch in name.chars() {
        match ch {
            '(' | '（' | '《' | '[' | '【' => depth += 1,
            ')' | '）' | '》' | ']' | '】' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    squash(&out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn song(name: &str, singer: &str, hash: &str, duration_ms: u64, privilege: i64) -> Song {
        Song {
            name: name.to_owned(),
            singer: singer.to_owned(),
            hash: hash.to_owned(),
            duration_ms,
            privilege,
            ..Song::default()
        }
    }

    #[test]
    fn replacement_accepts_a_reupload_of_the_same_recording() {
        let original = song(
            "阴天 (2026明日世界巡回演唱会北京站)",
            "汪苏泷、莫文蔚",
            "f78de2e4",
            225_000,
            5,
        );
        let reupload = song(
            "汪苏泷、莫文蔚《阴天 (2026明日世界巡回演唱会北京站)》",
            "汪苏泷、莫文蔚",
            "313c11d5",
            230_000,
            0,
        );
        assert!(is_replacement(&original, &reupload));
    }

    #[test]
    fn replacement_rejects_other_versions_other_songs_and_itself() {
        let original = song("阴天 (2026巡演北京站)", "汪苏泷", "f78de", 225_000, 5);
        assert!(!is_replacement(
            &original,
            &song("阴天 (Live)", "莫文蔚", "a", 247_000, 10)
        ));
        assert!(!is_replacement(&original, &song("嘉宾", "皮大大", "b", 225_000, 0)));
        assert!(!is_replacement(&original, &song("阴天", "汪苏泷", "f78de", 225_000, 5)));
        assert!(!is_replacement(
            &song("雨", "x", "c", 0, 5),
            &song("雨", "y", "d", 0, 0)
        ));
    }

    #[test]
    fn core_title_drops_version_suffixes() {
        assert_eq!(core_title("阴天（Live）"), "阴天");
        assert_eq!(core_title("汪苏泷、莫文蔚《阴天 (2026演唱会)》"), "汪苏泷、莫文蔚");
        assert_eq!(squash("MiXeD  Case"), "mixedcase");
    }
}
