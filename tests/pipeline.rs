use std::path::Path;

use image::{DynamicImage, Rgb, RgbImage};
use ochr::color::{Srgb, wcag_contrast};
use ochr::extract::analyze_image;
use ochr::output::png::{collect_table_rows, render_palette_table};
use ochr::palette::{ContrastLevel, GenerationConfig, PolarityMode, generate_palette};

fn synthetic_sunset_image() -> DynamicImage {
    let mut img = RgbImage::new(160, 120);
    for y in 0..120 {
        for x in 0..160 {
            let px = if y < 45 {
                // Deep twilight indigo sky
                Rgb([26, 38, 78])
            } else if y < 80 {
                // Warm sunset amber/coral horizon
                if x > 55 && x < 105 {
                    Rgb([238, 124, 54])
                } else {
                    Rgb([196, 86, 76])
                }
            } else {
                // Muted teal water reflection
                if (x + y) % 7 == 0 {
                    Rgb([56, 146, 152])
                } else {
                    Rgb([24, 42, 54])
                }
            };
            img.put_pixel(x, y, px);
        }
    }
    DynamicImage::ImageRgb8(img)
}

fn synthetic_monochrome_image() -> DynamicImage {
    let mut img = RgbImage::new(96, 96);
    for y in 0..96 {
        for x in 0..96 {
            let v = ((x + y) as f32 / 192.0 * 220.0 + 18.0) as u8;
            img.put_pixel(x, y, Rgb([v, v, v]));
        }
    }
    DynamicImage::ImageRgb8(img)
}

#[test]
fn full_pipeline_produces_contrast_verified_dark_and_light_schemes() {
    let img = synthetic_sunset_image();
    let seeds = analyze_image(&img, Path::new("sunset.png"), 16, 1.0).unwrap();
    let palette = generate_palette(
        "sunset.png".into(),
        seeds,
        GenerationConfig::default(),
    );

    assert_eq!(palette.ramps.primary.stops.len(), 12);
    assert_eq!(palette.ramps.neutral.stops.len(), 12);
    assert!(palette.schemes.dark.is_some());
    assert!(palette.schemes.light.is_some());

    for scheme in [
        palette.schemes.dark.as_ref().unwrap(),
        palette.schemes.light.as_ref().unwrap(),
    ] {
        let bg = Srgb::new(
            scheme.surfaces.background.rgb[0],
            scheme.surfaces.background.rgb[1],
            scheme.surfaces.background.rgb[2],
        );
        let fg = Srgb::new(
            scheme.foregrounds.fg.rgb[0],
            scheme.foregrounds.fg.rgb[1],
            scheme.foregrounds.fg.rgb[2],
        );
        let primary = Srgb::new(
            scheme.primary.base.rgb[0],
            scheme.primary.base.rgb[1],
            scheme.primary.base.rgb[2],
        );

        assert!(
            wcag_contrast(fg, bg) >= 10.0,
            "expected high fg/bg contrast in {} mode, got {}",
            scheme.polarity,
            wcag_contrast(fg, bg)
        );
        assert!(
            wcag_contrast(primary, bg) >= 4.5,
            "expected AA primary/bg contrast in {} mode, got {}",
            scheme.polarity,
            wcag_contrast(primary, bg)
        );
        assert!(scheme.contrast.contains_key("fg_on_bg"));
        assert!(scheme.contrast.contains_key("ansi_red_on_bg"));
    }

    // Serialization produces valid JSON with expected top-level sections.
    let json = serde_json::to_value(&palette).unwrap();
    assert!(json.get("meta").is_some());
    assert!(json.get("seeds").is_some());
    assert!(json.get("ramps").is_some());
    assert!(json.get("schemes").is_some());
}

#[test]
fn monochrome_image_is_handled_gracefully() {
    let img = synthetic_monochrome_image();
    let seeds = analyze_image(&img, Path::new("mono.png"), 12, 1.0).unwrap();
    assert!(seeds.stats.is_monochrome);

    let palette = generate_palette(
        "mono.png".into(),
        seeds,
        GenerationConfig {
            mode: PolarityMode::Dark,
            contrast: ContrastLevel::High,
            ..GenerationConfig::default()
        },
    );

    assert!(palette.schemes.dark.is_some());
    assert!(palette.schemes.light.is_none());

    let dark = palette.schemes.dark.as_ref().unwrap();
    assert!(dark.contrast["fg_on_bg"].wcag_ratio >= 13.0);
    assert!(dark.contrast["primary_on_bg"].wcag_ratio >= 6.0);
}

#[test]
fn extraction_is_deterministic() {
    let img = synthetic_sunset_image();
    let s1 = analyze_image(&img, Path::new("sunset.png"), 16, 1.0).unwrap();
    let s2 = analyze_image(&img, Path::new("sunset.png"), 16, 1.0).unwrap();
    let p1 = generate_palette("sunset.png".into(), s1, GenerationConfig::default());
    let p2 = generate_palette("sunset.png".into(), s2, GenerationConfig::default());

    assert_eq!(
        serde_json::to_string(&p1).unwrap(),
        serde_json::to_string(&p2).unwrap()
    );
}

#[test]
fn png_table_has_exact_row_and_column_geometry() {
    let img = synthetic_sunset_image();
    let seeds = analyze_image(&img, Path::new("sunset.png"), 16, 1.0).unwrap();
    let palette = generate_palette("sunset.png".into(), seeds, GenerationConfig::default());

    let rows = collect_table_rows(&palette);
    // 9 ramps + 3 rows for dark + 3 rows for light = 15 rows.
    assert_eq!(rows.len(), 15);

    let rendered = render_palette_table(&palette, 64);
    assert_eq!(rendered.width(), 768);
    assert_eq!(rendered.height(), 15 * 64);

    // Top-left cell matches neutral[25].
    let neutral_25 = palette.ramps.neutral.stops[0].1;
    let px = rendered.get_pixel(10, 10);
    assert_eq!([px[0], px[1], px[2]], [neutral_25.r, neutral_25.g, neutral_25.b]);
}
