use std::fmt::Write as _;
use std::sync::OnceLock;

use gpui_kit::SharedString;
use lyra_api::model::LyricLine;

pub(crate) fn index_label(index: usize) -> SharedString {
    static LABELS: OnceLock<Vec<SharedString>> = OnceLock::new();
    let labels = LABELS.get_or_init(|| (0..100).map(|i| SharedString::from(format!("{i:02}"))).collect());
    labels
        .get(index)
        .cloned()
        .unwrap_or_else(|| SharedString::from(format!("{index:02}")))
}

pub(crate) const QUALITY_CHOICES: &[(&str, &str)] = &[
    ("128", "标准 128K"),
    ("320", "高品 320K"),
    ("flac", "无损"),
    ("high", "Hi-Res"),
];

pub(crate) fn write_duration(buf: &mut String, ms: u64) {
    buf.clear();
    let total = ms / 1000;
    let (hours, minutes, seconds) = (total / 3600, (total % 3600) / 60, total % 60);
    if hours > 0 {
        let _ = write!(buf, "{hours}:{minutes:02}:{seconds:02}");
    } else {
        let _ = write!(buf, "{minutes}:{seconds:02}");
    }
}

pub(crate) fn format_duration(ms: u64) -> SharedString {
    let mut buf = String::new();
    write_duration(&mut buf, ms);
    SharedString::new(buf)
}

#[allow(clippy::cast_precision_loss)]
pub(crate) fn progress_percent(position_ms: u64, duration_ms: u64) -> f32 {
    if duration_ms == 0 {
        return 0.0;
    }
    let ratio = position_ms.min(duration_ms) as f64 / duration_ms as f64;
    (ratio * 100.0) as f32
}

pub(crate) fn lyric_index(lines: &[LyricLine], position_ms: u64) -> Option<usize> {
    lines.partition_point(|line| line.time_ms <= position_ms).checked_sub(1)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

    use super::*;

    fn line(time_ms: u64, text: &str) -> LyricLine {
        LyricLine {
            time_ms,
            text: text.to_owned(),
        }
    }

    #[test]
    fn duration_formats_minutes_and_hours() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(59_000), "0:59");
        assert_eq!(format_duration(226_000), "3:46");
        assert_eq!(format_duration(3_600_000), "1:00:00");
    }

    #[test]
    fn index_labels_are_two_digits_and_cached() {
        assert_eq!(index_label(0), "00");
        assert_eq!(index_label(7), "07");
        assert_eq!(index_label(42), "42");
        assert_eq!(index_label(123), "123");
        assert_eq!(index_label(7), index_label(7));
    }

    #[test]
    fn duration_is_written_into_a_reusable_buffer() {
        let mut buf = String::new();
        write_duration(&mut buf, 226_000);
        assert_eq!(buf, "3:46");
        write_duration(&mut buf, 61_000);
        assert_eq!(buf, "1:01");
    }

    #[test]
    fn lyric_index_finds_current_line() {
        let lines = vec![line(0, "a"), line(1000, "b"), line(2500, "c")];
        assert_eq!(lyric_index(&lines, 0), Some(0));
        assert_eq!(lyric_index(&lines, 999), Some(0));
        assert_eq!(lyric_index(&lines, 1000), Some(1));
        assert_eq!(lyric_index(&lines, 2600), Some(2));
        assert_eq!(lyric_index(&lines, 10_000), Some(2));
        assert_eq!(lyric_index(&[], 100), None);
        assert_eq!(lyric_index(&[line(1000, "x")], 0), None);
    }

    #[test]
    fn progress_percent_clamps_to_range() {
        assert_eq!(progress_percent(0, 0), 0.0);
        assert_eq!(progress_percent(50, 100), 50.0);
        assert_eq!(progress_percent(200, 100), 100.0);
    }

    #[test]
    fn quality_choices_keep_only_the_four_common_tiers() {
        let ids: Vec<&str> = QUALITY_CHOICES.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, vec!["128", "320", "flac", "high"]);
        for id in ["viper_clear", "viper_tape", "viper_atmos", "multitrack"] {
            assert!(!ids.contains(&id), "不应再提供 {id}");
        }
    }
}
