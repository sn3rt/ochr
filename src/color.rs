use serde::Serialize;

/// 8-bit sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Srgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// Linearized sRGB color in [0.0, 1.0] (may fall outside when checking gamut).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearRgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

/// Perceptual Oklab color (Bjorn Ottosson).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

/// Cylindrical Oklab (Oklch): `l` in [0, 1], `c >= 0`, `h` in [0, 360).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

/// HSL color: `h` in [0, 360), `s` and `l` in [0, 100].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Hsl {
    pub h: f64,
    pub s: f64,
    pub l: f64,
}

/// Serialized Oklch representation with rounded floating point precision.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OklchJson {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

/// Rich color payload serialized into palette JSON.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColorValue {
    pub hex: String,
    pub rgb: [u8; 3],
    pub hsl: Hsl,
    pub oklch: OklchJson,
}

/// Contrast verification metadata for a foreground/background color pair.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContrastPair {
    pub wcag_ratio: f64,
    pub wcag_grade: &'static str,
    pub apca_lc: f64,
}

impl Srgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn to_linear(self) -> LinearRgb {
        LinearRgb {
            r: srgb_channel_to_linear(self.r as f64 / 255.0),
            g: srgb_channel_to_linear(self.g as f64 / 255.0),
            b: srgb_channel_to_linear(self.b as f64 / 255.0),
        }
    }

    pub fn to_oklab(self) -> Oklab {
        self.to_linear().to_oklab()
    }

    pub fn to_oklch(self) -> Oklch {
        self.to_oklab().to_oklch()
    }

    pub fn to_hsl(self) -> Hsl {
        let r = self.r as f64 / 255.0;
        let g = self.g as f64 / 255.0;
        let b = self.b as f64 / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let delta = max - min;

        let (h, s) = if delta.abs() < 1e-10 {
            (0.0, 0.0)
        } else {
            let s = if l < 0.5 {
                delta / (max + min)
            } else {
                delta / (2.0 - max - min)
            };

            let raw_h = if (max - r).abs() < 1e-10 {
                ((g - b) / delta) % 6.0
            } else if (max - g).abs() < 1e-10 {
                (b - r) / delta + 2.0
            } else {
                (r - g) / delta + 4.0
            };

            (normalize_hue(raw_h * 60.0), s)
        };

        Hsl {
            h: round_to(h, 1),
            s: round_to(s * 100.0, 1),
            l: round_to(l * 100.0, 1),
        }
    }

    pub fn to_color_value(self) -> ColorValue {
        let oklch = self.to_oklch();
        ColorValue {
            hex: self.to_hex(),
            rgb: [self.r, self.g, self.b],
            hsl: self.to_hsl(),
            oklch: OklchJson {
                l: round_to(oklch.l, 4),
                c: round_to(oklch.c, 4),
                h: round_to(oklch.h, 2),
            },
        }
    }

    /// WCAG 2.1 relative luminance in [0.0, 1.0].
    pub fn relative_luminance(self) -> f64 {
        let lin = self.to_linear();
        0.2126 * lin.r + 0.7152 * lin.g + 0.0722 * lin.b
    }
}

impl LinearRgb {
    pub fn in_gamut(self) -> bool {
        const EPS: f64 = 1e-6;
        self.r >= -EPS
            && self.r <= 1.0 + EPS
            && self.g >= -EPS
            && self.g <= 1.0 + EPS
            && self.b >= -EPS
            && self.b <= 1.0 + EPS
    }

    pub fn to_srgb_clamped(self) -> Srgb {
        let r = (linear_channel_to_srgb(self.r.clamp(0.0, 1.0)) * 255.0).round() as u8;
        let g = (linear_channel_to_srgb(self.g.clamp(0.0, 1.0)) * 255.0).round() as u8;
        let b = (linear_channel_to_srgb(self.b.clamp(0.0, 1.0)) * 255.0).round() as u8;
        Srgb { r, g, b }
    }

    pub fn to_oklab(self) -> Oklab {
        let l = 0.4122214708 * self.r + 0.5363325363 * self.g + 0.0514459929 * self.b;
        let m = 0.2119034982 * self.r + 0.6806995451 * self.g + 0.1073969566 * self.b;
        let s = 0.0883024619 * self.r + 0.2817188376 * self.g + 0.6299787005 * self.b;

        let l_ = l.cbrt();
        let m_ = m.cbrt();
        let s_ = s.cbrt();

        Oklab {
            l: 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
            a: 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
            b: 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
        }
    }
}

impl Oklab {
    pub fn to_linear_rgb(self) -> LinearRgb {
        let l_ = self.l + 0.3963377774 * self.a + 0.2158037573 * self.b;
        let m_ = self.l - 0.1055613458 * self.a - 0.0638541728 * self.b;
        let s_ = self.l - 0.0894841775 * self.a - 1.2914855480 * self.b;

        let l = l_ * l_ * l_;
        let m = m_ * m_ * m_;
        let s = s_ * s_ * s_;

        LinearRgb {
            r: 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            g: -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            b: -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        }
    }

    pub fn to_oklch(self) -> Oklch {
        let c = (self.a * self.a + self.b * self.b).sqrt();
        let h = if c < 1e-7 {
            0.0
        } else {
            normalize_hue(self.b.atan2(self.a).to_degrees())
        };
        Oklch { l: self.l, c, h }
    }

    pub fn distance_sq(self, other: Self) -> f64 {
        let dl = self.l - other.l;
        let da = self.a - other.a;
        let db = self.b - other.b;
        dl * dl + da * da + db * db
    }

    pub fn distance(self, other: Self) -> f64 {
        self.distance_sq(other).sqrt()
    }
}

impl Oklch {
    pub fn new(l: f64, c: f64, h: f64) -> Self {
        Self {
            l: l.clamp(0.0, 1.0),
            c: c.max(0.0),
            h: normalize_hue(h),
        }
    }

    pub fn to_oklab(self) -> Oklab {
        let rad = self.h.to_radians();
        Oklab {
            l: self.l,
            a: self.c * rad.cos(),
            b: self.c * rad.sin(),
        }
    }

    /// Gamut-mapped conversion into 8-bit sRGB preserving perceptual lightness `L` and hue `H`.
    pub fn to_srgb(self) -> Srgb {
        let l = self.l.clamp(0.0, 1.0);
        if l <= 1e-6 {
            return Srgb::new(0, 0, 0);
        }
        if l >= 1.0 - 1e-6 {
            return Srgb::new(255, 255, 255);
        }

        let target = Oklch {
            l,
            c: self.c.max(0.0),
            h: normalize_hue(self.h),
        };

        let lin = target.to_oklab().to_linear_rgb();
        if lin.in_gamut() {
            return lin.to_srgb_clamped();
        }

        let max_c = max_chroma_for_lh(l, target.h);
        Oklch {
            l,
            c: target.c.min(max_c),
            h: target.h,
        }
        .to_oklab()
        .to_linear_rgb()
        .to_srgb_clamped()
    }
}

/// Maximum in-gamut sRGB Oklch chroma at the given perceptual lightness `l` and hue `h`.
pub fn max_chroma_for_lh(l: f64, h: f64) -> f64 {
    if l <= 1e-6 || l >= 1.0 - 1e-6 {
        return 0.0;
    }

    let h = normalize_hue(h);
    let mut lo = 0.0_f64;
    let mut hi = 0.45_f64;

    for _ in 0..28 {
        let mid = 0.5 * (lo + hi);
        let lin = Oklch { l, c: mid, h }.to_oklab().to_linear_rgb();
        if lin.in_gamut() {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    lo
}

/// WCAG 2.1 contrast ratio in [1.0, 21.0].
pub fn wcag_contrast(a: Srgb, b: Srgb) -> f64 {
    let l1 = a.relative_luminance();
    let l2 = b.relative_luminance();
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn wcag_grade(ratio: f64) -> &'static str {
    if ratio >= 7.0 {
        "AAA"
    } else if ratio >= 4.5 {
        "AA"
    } else if ratio >= 3.0 {
        "AA-Large"
    } else {
        "Fail"
    }
}

/// APCA-W3 (0.0.98G-4g) perceptual contrast value `Lc` in approximately [-108, +106].
/// Positive indicates dark text on light background; negative indicates light text on dark background.
pub fn apca_contrast(text: Srgb, bg: Srgb) -> f64 {
    fn apca_y(c: Srgb) -> f64 {
        let r = (c.r as f64 / 255.0).powf(2.4);
        let g = (c.g as f64 / 255.0).powf(2.4);
        let b = (c.b as f64 / 255.0).powf(2.4);
        let mut y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
        if y < 0.022 {
            y += (0.022 - y).powf(1.414);
        }
        y
    }

    let y_txt = apca_y(text);
    let y_bg = apca_y(bg);

    if (y_bg - y_txt).abs() < 0.0005 {
        return 0.0;
    }

    if y_bg > y_txt {
        let sapc = (y_bg.powf(0.56) - y_txt.powf(0.57)) * 1.14;
        if sapc < 0.1 {
            0.0
        } else {
            (sapc - 0.027) * 100.0
        }
    } else {
        let sapc = (y_bg.powf(0.65) - y_txt.powf(0.62)) * 1.14;
        if sapc > -0.1 {
            0.0
        } else {
            (sapc + 0.027) * 100.0
        }
    }
}

pub fn contrast_pair(fg: Srgb, bg: Srgb) -> ContrastPair {
    let ratio = wcag_contrast(fg, bg);
    let apca = apca_contrast(fg, bg);
    ContrastPair {
        wcag_ratio: round_to(ratio, 2),
        wcag_grade: wcag_grade(ratio),
        apca_lc: round_to(apca, 1),
    }
}

/// Adjusts `color` lightness in Oklch (preserving hue and keeping chroma gamut-mapped)
/// so its WCAG contrast ratio against `bg` is at least `min_ratio`.
pub fn ensure_contrast(color: Oklch, bg: Srgb, min_ratio: f64, prefer_lighter: bool) -> Srgb {
    let initial = color.to_srgb();
    if wcag_contrast(initial, bg) >= min_ratio {
        return initial;
    }

    let search_direction = |go_lighter: bool| -> Option<(f64, Srgb)> {
        let extreme_l = if go_lighter { 0.995 } else { 0.005 };
        let extreme_srgb = Oklch::new(extreme_l, color.c * 0.25, color.h).to_srgb();
        if wcag_contrast(extreme_srgb, bg) < min_ratio {
            return None;
        }

        let mut lo = color.l;
        let mut hi = extreme_l;
        let mut best = extreme_srgb;
        let mut best_l = extreme_l;

        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            let candidate = Oklch::new(mid, color.c, color.h).to_srgb();
            if wcag_contrast(candidate, bg) >= min_ratio {
                best = candidate;
                best_l = mid;
                hi = mid;
            } else {
                lo = mid;
            }
        }

        Some(((best_l - color.l).abs(), best))
    };

    if let Some((_, srgb)) = search_direction(prefer_lighter) {
        return srgb;
    }
    if let Some((_, srgb)) = search_direction(!prefer_lighter) {
        return srgb;
    }

    // Fallback: pick whichever extreme (white or black) maximizes contrast against `bg`.
    let white = Srgb::new(255, 255, 255);
    let black = Srgb::new(0, 0, 0);
    if wcag_contrast(white, bg) >= wcag_contrast(black, bg) {
        white
    } else {
        black
    }
}

/// Pick best contrasting ink (very light or very dark tinted neutral) on top of a colored surface.
pub fn best_on_color(surface: Srgb, neutral_hue: f64, min_ratio: f64) -> Srgb {
    let light_ink = Oklch::new(0.97, 0.01, neutral_hue).to_srgb();
    let dark_ink = Oklch::new(0.15, 0.015, neutral_hue).to_srgb();

    let c_light = wcag_contrast(light_ink, surface);
    let c_dark = wcag_contrast(dark_ink, surface);

    if c_light >= c_dark {
        if c_light >= min_ratio {
            light_ink
        } else {
            ensure_contrast(Oklch::new(0.97, 0.01, neutral_hue), surface, min_ratio, true)
        }
    } else if c_dark >= min_ratio {
        dark_ink
    } else {
        ensure_contrast(
            Oklch::new(0.15, 0.015, neutral_hue),
            surface,
            min_ratio,
            false,
        )
    }
}

/// Normalize an angle in degrees to [0, 360).
pub fn normalize_hue(h: f64) -> f64 {
    let mut x = h % 360.0;
    if x < 0.0 {
        x += 360.0;
    }
    if (x - 360.0).abs() < 1e-9 || x.is_nan() {
        0.0
    } else {
        x
    }
}

/// Shortest signed angular difference from `from` to `to` in (-180, 180].
pub fn shortest_hue_delta(from: f64, to: f64) -> f64 {
    let mut delta = (normalize_hue(to) - normalize_hue(from) + 540.0) % 360.0 - 180.0;
    if delta <= -180.0 {
        delta += 360.0;
    }
    delta
}

/// Absolute angular distance between two hues in [0, 180].
pub fn hue_distance(a: f64, b: f64) -> f64 {
    shortest_hue_delta(a, b).abs()
}

/// Gently pulls `target_hue` toward `anchor_hue` by `strength` in [0, 1],
/// capped at `max_shift_deg` so semantic colors remain recognizable.
pub fn harmonize_hue(target_hue: f64, anchor_hue: f64, strength: f64, max_shift_deg: f64) -> f64 {
    let strength = strength.clamp(0.0, 1.0);
    let delta = shortest_hue_delta(target_hue, anchor_hue);
    let shift = (delta * strength).clamp(-max_shift_deg, max_shift_deg);
    normalize_hue(target_hue + shift)
}

pub fn round_to(val: f64, decimals: i32) -> f64 {
    let factor = 10_f64.powi(decimals);
    let r = (val * factor).round() / factor;
    if r == 0.0 { 0.0 } else { r }
}

fn srgb_channel_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_channel_to_srgb(c: f64) -> f64 {
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_oklab_roundtrip() {
        let samples = [
            Srgb::new(0, 0, 0),
            Srgb::new(255, 255, 255),
            Srgb::new(255, 0, 0),
            Srgb::new(0, 255, 0),
            Srgb::new(0, 0, 255),
            Srgb::new(196, 134, 62),
            Srgb::new(42, 117, 168),
            Srgb::new(128, 128, 128),
        ];

        for c in samples {
            let back = c.to_oklch().to_srgb();
            assert!(
                (c.r as i16 - back.r as i16).abs() <= 1
                    && (c.g as i16 - back.g as i16).abs() <= 1
                    && (c.b as i16 - back.b as i16).abs() <= 1,
                "roundtrip mismatch: {c:?} -> {back:?}"
            );
        }
    }

    #[test]
    fn wcag_contrast_extremes() {
        let ratio = wcag_contrast(Srgb::new(255, 255, 255), Srgb::new(0, 0, 0));
        assert!((ratio - 21.0).abs() < 1e-6);
        assert_eq!(wcag_grade(ratio), "AAA");
    }

    #[test]
    fn ensure_contrast_reaches_target() {
        let bg = Srgb::new(24, 24, 32);
        let low_contrast = Oklch::new(0.35, 0.14, 250.0);
        let fixed = ensure_contrast(low_contrast, bg, 4.5, true);
        assert!(wcag_contrast(fixed, bg) >= 4.5);
    }

    #[test]
    fn harmonize_hue_stays_bounded() {
        let h = harmonize_hue(25.0, 200.0, 1.0, 18.0);
        assert!(hue_distance(25.0, h) <= 18.0 + 1e-6);
    }
}
