use gpui_kit::{Hsla, hsla};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AlbumPalette {
    pub(crate) hue_primary: f32,
    pub(crate) sat_primary: f32,
    pub(crate) hue_secondary: f32,
    pub(crate) sat_secondary: f32,
    pub(crate) primary: Hsla,
    pub(crate) secondary: Hsla,
    pub(crate) glow: Hsla,
    pub(crate) surface_tint: Hsla,
}

impl Default for AlbumPalette {
    fn default() -> Self {
        Self {
            hue_primary: 215.0,
            sat_primary: 0.14,
            hue_secondary: 185.0,
            sat_secondary: 0.12,
            primary: hsla(215.0 / 360.0, 0.16, 0.88, 0.24),
            secondary: hsla(185.0 / 360.0, 0.14, 0.90, 0.20),
            glow: hsla(215.0 / 360.0, 0.16, 0.82, 0.24),
            surface_tint: hsla(215.0 / 360.0, 0.10, 0.97, 1.0),
        }
    }
}

impl AlbumPalette {
    /// Top-left stop for full-bleed lyrics diagonal gradient (no blur primitives needed in GPUI).
    pub(crate) fn gradient_top(&self, dark: bool) -> Hsla {
        let h = self.hue_primary / 360.0;
        if dark {
            hsla(h, (self.sat_primary * 0.42).clamp(0.10, 0.26), 0.13, 1.0)
        } else {
            hsla(h, (self.sat_primary * 0.34).clamp(0.08, 0.22), 0.955, 1.0)
        }
    }

    /// Bottom-right stop for full-bleed lyrics diagonal gradient (<= 30 deg hue shift).
    pub(crate) fn gradient_bottom(&self, dark: bool) -> Hsla {
        let diff = ((self.hue_secondary - self.hue_primary + 540.0) % 360.0) - 180.0;
        let clamped_hue = (self.hue_primary + diff.clamp(-28.0, 28.0) + 360.0) % 360.0;
        let h = clamped_hue / 360.0;
        if dark {
            hsla(h, (self.sat_secondary * 0.30).clamp(0.06, 0.18), 0.075, 1.0)
        } else {
            hsla(h, (self.sat_secondary * 0.22).clamp(0.05, 0.14), 0.985, 1.0)
        }
    }
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = f32::midpoint(max, min);
    if (max - min).abs() < 1e-4 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - r).abs() < 1e-4 {
        (g - b) / d + (if g < b { 6.0 } else { 0.0 })
    } else if (max - g).abs() < 1e-4 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h *= 60.0;
    (h, s, l)
}

#[derive(Default, Clone, Copy)]
struct Bucket {
    count: usize,
    sum_h: f32,
    sum_s: f32,
    sum_l: f32,
}

pub(crate) fn extract_palette_from_bytes(bytes: &[u8]) -> Option<AlbumPalette> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return None;
    }

    let step_x = (width / 50).max(1);
    let step_y = (height / 50).max(1);

    let mut buckets = [Bucket::default(); 12];
    let mut total_valid = 0;

    for y in (0..height).step_by(step_y as usize) {
        for x in (0..width).step_by(step_x as usize) {
            let pixel = img.get_pixel(x, y);
            if pixel[3] < 128 {
                continue;
            }
            let r = f32::from(pixel[0]) / 255.0;
            let g = f32::from(pixel[1]) / 255.0;
            let b = f32::from(pixel[2]) / 255.0;
            let (h, s, l) = rgb_to_hsl(r, g, b);

            if s < 0.18 || l < 0.18 || l > 0.93 {
                continue;
            }

            let bucket_idx = ((h / 30.0) as usize).min(11);
            let b = &mut buckets[bucket_idx];
            b.count += 1;
            b.sum_h += h;
            b.sum_s += s;
            b.sum_l += l;
            total_valid += 1;
        }
    }

    if total_valid < 10 {
        return None;
    }

    let mut indices: [usize; 12] = std::array::from_fn(|i| i);
    indices.sort_by_key(|&idx| std::cmp::Reverse(buckets[idx].count));

    let b1 = buckets[indices[0]];
    if b1.count == 0 {
        return None;
    }

    let c1_count = b1.count as f32;
    let h1 = b1.sum_h / c1_count;
    let s1 = (b1.sum_s / c1_count).clamp(0.32, 0.72);
    let l1 = (b1.sum_l / c1_count).clamp(0.68, 0.86);

    let mut second_idx = None;
    for &idx in &indices[1..] {
        let b = buckets[idx];
        if b.count > 0 {
            let h = b.sum_h / (b.count as f32);
            let diff = (h - h1).abs();
            let angle_diff = diff.min(360.0 - diff);
            if angle_diff >= 25.0 {
                second_idx = Some(idx);
                break;
            }
        }
    }

    let (h2, s2, l2) = if let Some(idx) = second_idx {
        let b2 = buckets[idx];
        let c2_count = b2.count as f32;
        (
            b2.sum_h / c2_count,
            (b2.sum_s / c2_count).clamp(0.30, 0.70),
            (b2.sum_l / c2_count).clamp(0.68, 0.86),
        )
    } else {
        ((h1 + 35.0) % 360.0, s1 * 0.85, l1.clamp(0.70, 0.86))
    };

    Some(AlbumPalette {
        hue_primary: h1,
        sat_primary: s1,
        hue_secondary: h2,
        sat_secondary: s2,
        primary: hsla(h1 / 360.0, s1, l1, 0.20),
        secondary: hsla(h2 / 360.0, s2, l2, 0.16),
        glow: hsla(h1 / 360.0, s1, l1, 0.24),
        surface_tint: hsla(h1 / 360.0, (s1 * 0.30).clamp(0.08, 0.22), 0.97, 1.0),
    })
}

pub(crate) fn fallback_palette(title: &str, singer: &str) -> AlbumPalette {
    let mut hash: u32 = 2166136261;
    for b in title.bytes().chain(singer.bytes()) {
        hash = (hash ^ (b as u32)).wrapping_mul(16777619);
    }

    let hues = [210.0, 240.0, 340.0, 20.0, 165.0, 270.0, 35.0, 195.0];
    let h1 = hues[(hash as usize) % hues.len()];
    let h2 = (h1 + 26.0) % 360.0;

    AlbumPalette {
        hue_primary: h1,
        sat_primary: 0.42,
        hue_secondary: h2,
        sat_secondary: 0.36,
        primary: hsla(h1 / 360.0, 0.45, 0.82, 0.18),
        secondary: hsla(h2 / 360.0, 0.40, 0.80, 0.14),
        glow: hsla(h1 / 360.0, 0.42, 0.76, 0.22),
        surface_tint: hsla(h1 / 360.0, 0.14, 0.97, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_palette_produces_luminous_light_colors() {
        let p = fallback_palette("LOVE", "周杰伦");
        assert!(p.primary.l >= 0.70);
        assert!(p.secondary.l >= 0.70);
        assert!(p.surface_tint.l >= 0.94);
    }

    #[test]
    fn rgb_to_hsl_calculates_correct_hue() {
        let (h, s, l) = rgb_to_hsl(1.0, 0.0, 0.0);
        assert!((h - 0.0).abs() < 1e-3);
        assert!((s - 1.0).abs() < 1e-3);
        assert!((l - 0.5).abs() < 1e-3);

        let (h, s, l) = rgb_to_hsl(245.0 / 255.0, 168.0 / 255.0, 184.0 / 255.0);
        assert!((340.0..=355.0).contains(&h), "Hue should be pinkish, got {h}");
        assert!(s >= 0.70, "Saturation should be high, got {s}");
        assert!(l >= 0.75, "Lightness should be high, got {l}");
    }
}
