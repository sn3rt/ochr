use std::path::Path;

use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView};
use serde::Serialize;

use crate::color::{
    ColorValue, Oklab, Oklch, Srgb, hue_distance, normalize_hue, round_to,
};
use crate::error::{OchrError, Result};

const MAX_ANALYSIS_DIM: u32 = 256;
const KMEANS_MAX_ITERS: usize = 25;
const KMEANS_EPSILON_SQ: f64 = 1e-7;

/// High-level statistical summary of the analyzed image.
#[derive(Debug, Clone, Serialize)]
pub struct ImageStats {
    pub width: u32,
    pub height: u32,
    pub analyzed_pixels: usize,
    pub mean_lightness: f64,
    pub mean_chroma: f64,
    pub dominant_hue: f64,
    pub is_monochrome: bool,
    pub suggested_mode: &'static str,
}

/// A single extracted Oklab cluster with population weight and perceptual salience.
#[derive(Debug, Clone)]
pub struct ExtractedCluster {
    pub srgb: Srgb,
    pub oklch: Oklch,
    pub oklab: Oklab,
    pub weight: f64,
    pub salience: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExtractedClusterJson {
    pub color: ColorValue,
    pub weight: f64,
    pub salience: f64,
}

impl ExtractedCluster {
    pub fn to_json(&self) -> ExtractedClusterJson {
        ExtractedClusterJson {
            color: self.srgb.to_color_value(),
            weight: round_to(self.weight, 4),
            salience: round_to(self.salience, 4),
        }
    }
}

/// Selected role seeds derived from the image's extracted clusters.
#[derive(Debug, Clone)]
pub struct PaletteSeeds {
    pub neutral: Oklch,
    pub neutral_variant: Oklch,
    pub primary: Oklch,
    pub secondary: Oklch,
    pub tertiary: Oklch,
    pub extracted: Vec<ExtractedCluster>,
    pub stats: ImageStats,
}

/// Load an image from disk and extract perceptual seeds and stats.
pub fn analyze_image_path(path: &Path, num_clusters: usize, chroma_boost: f64) -> Result<PaletteSeeds> {
    let img = image::open(path).map_err(|source| OchrError::ImageLoad {
        path: path.to_path_buf(),
        source,
    })?;

    analyze_image(&img, path, num_clusters, chroma_boost)
}

/// Analyze an already-loaded `DynamicImage` (useful for tests and library usage).
pub fn analyze_image(
    img: &DynamicImage,
    source_path: &Path,
    num_clusters: usize,
    chroma_boost: f64,
) -> Result<PaletteSeeds> {
    let (orig_w, orig_h) = img.dimensions();
    let resized = if orig_w > MAX_ANALYSIS_DIM || orig_h > MAX_ANALYSIS_DIM {
        img.resize(MAX_ANALYSIS_DIM, MAX_ANALYSIS_DIM, FilterType::Triangle)
    } else {
        img.clone()
    };

    let rgba = resized.to_rgba8();
    let mut pixels: Vec<Oklab> = Vec::with_capacity((rgba.width() * rgba.height()) as usize);

    for px in rgba.pixels() {
        if px[3] < 128 {
            continue;
        }
        let srgb = Srgb::new(px[0], px[1], px[2]);
        pixels.push(srgb.to_oklab());
    }

    if pixels.is_empty() {
        return Err(OchrError::NoOpaquePixels {
            path: source_path.to_path_buf(),
        });
    }

    let stats = compute_stats(orig_w, orig_h, &pixels);
    let k = num_clusters.clamp(4, 32).min(pixels.len());
    let mut clusters = kmeans_oklab(&pixels, k);

    // Sort clusters by descending salience for inspection and role selection.
    clusters.sort_by(|a, b| b.salience.total_cmp(&a.salience));

    let seeds = select_seeds(clusters, stats, chroma_boost);
    Ok(seeds)
}

fn compute_stats(width: u32, height: u32, pixels: &[Oklab]) -> ImageStats {
    let n = pixels.len() as f64;
    let mut sum_l = 0.0;
    let mut sum_c = 0.0;
    let mut hue_cos = 0.0;
    let mut hue_sin = 0.0;
    let mut max_c = 0.0_f64;

    for lab in pixels {
        let lch = lab.to_oklch();
        sum_l += lch.l;
        sum_c += lch.c;
        if lch.c > max_c {
            max_c = lch.c;
        }
        let w = lch.c * lch.c;
        let rad = lch.h.to_radians();
        hue_cos += w * rad.cos();
        hue_sin += w * rad.sin();
    }

    let mean_l = sum_l / n;
    let mean_c = sum_c / n;
    let dominant_hue = if (hue_cos * hue_cos + hue_sin * hue_sin).sqrt() < 1e-8 {
        240.0
    } else {
        normalize_hue(hue_sin.atan2(hue_cos).to_degrees())
    };
    let is_monochrome = mean_c < 0.018 && max_c < 0.045;
    let suggested_mode = if mean_l < 0.52 { "dark" } else { "light" };

    ImageStats {
        width,
        height,
        analyzed_pixels: pixels.len(),
        mean_lightness: round_to(mean_l, 4),
        mean_chroma: round_to(mean_c, 4),
        dominant_hue: round_to(dominant_hue, 2),
        is_monochrome,
        suggested_mode,
    }
}

/// Deterministic K-Means++ in Oklab space using farthest-point seeding so rare vivid accents
/// are preserved alongside dominant tones.
fn kmeans_oklab(pixels: &[Oklab], k: usize) -> Vec<ExtractedCluster> {
    let n = pixels.len();
    if n == 0 {
        return Vec::new();
    }

    // 1. Seed first centroid near the global Oklab mean.
    let mean = {
        let mut sl = 0.0;
        let mut sa = 0.0;
        let mut sb = 0.0;
        for p in pixels {
            sl += p.l;
            sa += p.a;
            sb += p.b;
        }
        let inv = 1.0 / n as f64;
        Oklab {
            l: sl * inv,
            a: sa * inv,
            b: sb * inv,
        }
    };

    let first = *pixels
        .iter()
        .min_by(|a, b| a.distance_sq(mean).total_cmp(&b.distance_sq(mean)))
        .unwrap();

    let mut centroids = Vec::with_capacity(k);
    centroids.push(first);

    // 2. Deterministic farthest-point K-Means++ seeding.
    let mut min_dist_sq: Vec<f64> = pixels.iter().map(|p| p.distance_sq(first)).collect();

    while centroids.len() < k {
        let mut best_idx = 0usize;
        let mut best_dist = -1.0_f64;
        for (i, &d) in min_dist_sq.iter().enumerate() {
            if d > best_dist {
                best_dist = d;
                best_idx = i;
            }
        }
        if best_dist <= 1e-10 {
            break;
        }
        let next = pixels[best_idx];
        centroids.push(next);
        for (i, p) in pixels.iter().enumerate() {
            let d = p.distance_sq(next);
            if d < min_dist_sq[i] {
                min_dist_sq[i] = d;
            }
        }
    }

    let actual_k = centroids.len();
    let mut assignments = vec![0usize; n];

    // 3. Lloyd iterations.
    for _ in 0..KMEANS_MAX_ITERS {
        let mut sum_l = vec![0.0; actual_k];
        let mut sum_a = vec![0.0; actual_k];
        let mut sum_b = vec![0.0; actual_k];
        let mut counts = vec![0usize; actual_k];

        for (idx, p) in pixels.iter().enumerate() {
            let mut best_c = 0usize;
            let mut best_d = f64::INFINITY;
            for (ci, c) in centroids.iter().enumerate() {
                let d = p.distance_sq(*c);
                if d < best_d {
                    best_d = d;
                    best_c = ci;
                }
            }
            assignments[idx] = best_c;
            sum_l[best_c] += p.l;
            sum_a[best_c] += p.a;
            sum_b[best_c] += p.b;
            counts[best_c] += 1;
        }

        let mut max_shift_sq = 0.0_f64;
        for ci in 0..actual_k {
            if counts[ci] == 0 {
                continue;
            }
            let inv = 1.0 / counts[ci] as f64;
            let updated = Oklab {
                l: sum_l[ci] * inv,
                a: sum_a[ci] * inv,
                b: sum_b[ci] * inv,
            };
            let shift = centroids[ci].distance_sq(updated);
            if shift > max_shift_sq {
                max_shift_sq = shift;
            }
            centroids[ci] = updated;
        }

        if max_shift_sq < KMEANS_EPSILON_SQ {
            break;
        }
    }

    // 4. Compute final cluster weights and perceptual salience.
    let mut counts = vec![0usize; actual_k];
    for &c in &assignments {
        counts[c] += 1;
    }

    let total = n as f64;
    let mut clusters = Vec::with_capacity(actual_k);
    for (ci, lab) in centroids.into_iter().enumerate() {
        if counts[ci] == 0 {
            continue;
        }
        let weight = counts[ci] as f64 / total;
        let lch = lab.to_oklch();
        let srgb = lch.to_srgb();
        let salience = compute_salience(weight, lch);
        clusters.push(ExtractedCluster {
            srgb,
            oklch: lch,
            oklab: lab,
            weight,
            salience,
        });
    }

    clusters
}

fn compute_salience(weight: f64, lch: Oklch) -> f64 {
    // Sub-linear population weight prevents large flat backgrounds from hiding vivid accents.
    let pop_term = weight.powf(0.35);
    // Reward chroma smoothly without letting tiny ultra-neon specks completely overpower mid-tones.
    let chroma_term = 0.08 + (lch.c / 0.16).min(1.6);
    // Prefer balanced lightness over crushed blacks or clipped whites.
    let light_penalty = ((lch.l - 0.56).abs() / 0.56).powf(1.6).min(0.85);
    let light_term = 1.0 - light_penalty;

    pop_term * chroma_term * light_term
}

fn select_seeds(
    clusters: Vec<ExtractedCluster>,
    stats: ImageStats,
    chroma_boost: f64,
) -> PaletteSeeds {
    let boost = chroma_boost.clamp(0.5, 2.0);

    // Primary seed: highest salience cluster with reasonable chroma (or fallback to most populous).
    let primary_cluster = clusters
        .iter()
        .find(|c| c.weight >= 0.008 && c.oklch.c >= 0.03)
        .or_else(|| clusters.first())
        .cloned()
        .unwrap();

    let primary = if stats.is_monochrome {
        Oklch::new(0.56, (primary_cluster.oklch.c * boost).clamp(0.0, 0.03), stats.dominant_hue)
    } else {
        Oklch::new(
            primary_cluster.oklch.l.clamp(0.42, 0.72),
            (primary_cluster.oklch.c * boost).clamp(0.08, 0.24),
            primary_cluster.oklch.h,
        )
    };

    // Secondary seed: distinct hue & perceptual distance from primary, or synthesized analogous accent.
    let secondary = clusters
        .iter()
        .find(|c| {
            c.weight >= 0.006
                && c.oklch.c >= 0.035
                && hue_distance(c.oklch.h, primary.h) >= 28.0
                && c.oklab.distance(primary.to_oklab()) >= 0.10
        })
        .map(|c| {
            Oklch::new(
                c.oklch.l.clamp(0.42, 0.72),
                (c.oklch.c * boost).clamp(0.06, 0.21),
                c.oklch.h,
            )
        })
        .unwrap_or_else(|| {
            if stats.is_monochrome {
                Oklch::new(0.55, (primary.c * 0.8).clamp(0.0, 0.025), normalize_hue(primary.h + 30.0))
            } else {
                Oklch::new(
                    0.56,
                    (primary.c * 0.78).clamp(0.06, 0.16),
                    normalize_hue(primary.h + 42.0),
                )
            }
        });

    // Tertiary seed: distinct from both primary and secondary, or synthesized split-complementary accent.
    let tertiary = clusters
        .iter()
        .find(|c| {
            c.weight >= 0.005
                && c.oklch.c >= 0.035
                && hue_distance(c.oklch.h, primary.h) >= 28.0
                && hue_distance(c.oklch.h, secondary.h) >= 28.0
        })
        .map(|c| {
            Oklch::new(
                c.oklch.l.clamp(0.44, 0.74),
                (c.oklch.c * boost).clamp(0.06, 0.21),
                c.oklch.h,
            )
        })
        .unwrap_or_else(|| {
            if stats.is_monochrome {
                Oklch::new(0.58, (primary.c * 0.6).clamp(0.0, 0.02), normalize_hue(primary.h - 30.0))
            } else {
                // Pick the opposite side of the color wheel furthest from secondary.
                let cand_a = normalize_hue(primary.h + 150.0);
                let cand_b = normalize_hue(primary.h - 150.0);
                let best_h = if hue_distance(cand_a, secondary.h) >= hue_distance(cand_b, secondary.h) {
                    cand_a
                } else {
                    cand_b
                };
                Oklch::new(0.58, (primary.c * 0.82).clamp(0.07, 0.17), best_h)
            }
        });

    // Neutral seed: biased toward the image's most populous low-chroma / background region,
    // gently tinted with the dominant atmosphere while keeping surfaces clean.
    let neutral_hue = clusters
        .iter()
        .max_by(|a, b| {
            let score_a = a.weight / (1.0 + a.oklch.c * 8.0);
            let score_b = b.weight / (1.0 + b.oklch.c * 8.0);
            score_a.total_cmp(&score_b)
        })
        .filter(|c| c.oklch.c >= 0.01)
        .map(|c| c.oklch.h)
        .unwrap_or(primary.h);

    let neutral_c = if stats.is_monochrome {
        (stats.mean_chroma * 0.5).clamp(0.0, 0.008)
    } else {
        (stats.mean_chroma * 0.16).clamp(0.006, 0.020)
    };

    let neutral_variant_c = if stats.is_monochrome {
        (stats.mean_chroma * 0.8).clamp(0.0, 0.015)
    } else {
        (neutral_c * 2.1).clamp(0.016, 0.042)
    };

    let neutral = Oklch::new(0.50, neutral_c, neutral_hue);
    let neutral_variant = Oklch::new(0.50, neutral_variant_c, primary.h);

    PaletteSeeds {
        neutral,
        neutral_variant,
        primary,
        secondary,
        tertiary,
        extracted: clusters,
        stats,
    }
}
