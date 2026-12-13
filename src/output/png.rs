use std::fs;
use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::{Rgb, RgbImage};

use crate::color::{ColorValue, Oklch, Srgb, best_on_color};
use crate::error::{OchrError, Result};
use crate::palette::{GeneratedPalette, RAMP_STOPS, ThemeScheme};

const FONT_SANS_BYTES: &[u8] = include_bytes!("../../assets/fonts/OpenSans-Semibold.ttf");
const FONT_MONO_BYTES: &[u8] = include_bytes!("../../assets/fonts/LiberationMono-Regular.ttf");

const CORE_HEADERS: [&str; 12] = [
    "bg", "dim", "surf", "high", "max", "border", "muted", "fg", "primary", "second", "tert",
    "error",
];

const ANSI_HEADERS: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

/// Collect all ordered rows of swatches for programmatic inspection and testing.
pub fn collect_table_rows(palette: &GeneratedPalette) -> Vec<Vec<Srgb>> {
    let mut rows: Vec<Vec<Srgb>> = vec![
        palette.ramps.neutral.srgb_colors(),
        palette.ramps.neutral_variant.srgb_colors(),
        palette.ramps.primary.srgb_colors(),
        palette.ramps.secondary.srgb_colors(),
        palette.ramps.tertiary.srgb_colors(),
        palette.ramps.error.srgb_colors(),
        palette.ramps.warning.srgb_colors(),
        palette.ramps.success.srgb_colors(),
        palette.ramps.info.srgb_colors(),
    ];

    for scheme in [&palette.schemes.dark, &palette.schemes.light]
        .into_iter()
        .flatten()
    {
        let preview = scheme.preview_rows();
        rows.push(preview.core_12.to_vec());
        rows.push(preview.ansi_normal_8.to_vec());
        rows.push(preview.ansi_bright_8.to_vec());
    }

    rows
}

struct SheetTheme {
    canvas_bg: Srgb,
    fg: Srgb,
    fg_muted: Srgb,
    divider: Srgb,
    accent: Srgb,
    neutral_hue: f64,
}

impl SheetTheme {
    fn from_palette(palette: &GeneratedPalette) -> Self {
        let to_srgb = |c: &ColorValue| Srgb::new(c.rgb[0], c.rgb[1], c.rgb[2]);
        let neutral_hue = palette.seeds.neutral.oklch.h;

        if let Some(dark) = &palette.schemes.dark {
            let bg_lch = to_srgb(&dark.surfaces.surface_dim).to_oklch();
            let canvas_bg = Oklch::new((bg_lch.l - 0.015).max(0.08), bg_lch.c * 0.9, bg_lch.h).to_srgb();
            Self {
                canvas_bg,
                fg: to_srgb(&dark.foregrounds.fg),
                fg_muted: to_srgb(&dark.foregrounds.fg_muted),
                divider: to_srgb(&dark.borders.border_subtle),
                accent: to_srgb(&dark.primary.base),
                neutral_hue,
            }
        } else if let Some(light) = &palette.schemes.light {
            Self {
                canvas_bg: to_srgb(&light.surfaces.background),
                fg: to_srgb(&light.foregrounds.fg),
                fg_muted: to_srgb(&light.foregrounds.fg_muted),
                divider: to_srgb(&light.borders.border_subtle),
                accent: to_srgb(&light.primary.base),
                neutral_hue,
            }
        } else {
            Self {
                canvas_bg: Srgb::new(18, 19, 24),
                fg: Srgb::new(236, 238, 244),
                fg_muted: Srgb::new(154, 160, 174),
                divider: Srgb::new(42, 45, 56),
                accent: to_srgb(&palette.seeds.primary),
                neutral_hue,
            }
        }
    }
}

struct Layout {
    cell_h: u32,
    cell_w_12: u32,
    cell_w_8: u32,
    gap: u32,
    radius: f32,
    pad_x: u32,
    pad_y: u32,
    grid_x: u32,
    grid_w: u32,
    header_h: u32,
    section_title_h: u32,
    col_header_h: u32,
    section_gap: u32,
    sub_gap: u32,
    show_hex: bool,
    title_px: f32,
    section_px: f32,
    row_label_px: f32,
    col_header_px: f32,
    hex_px: f32,
}

impl Layout {
    fn new(cell_height: u32) -> Self {
        let cell_h = cell_height.max(16);
        let scale = cell_h as f32 / 64.0;
        let gap = ((cell_h as f32 * 0.125).round() as u32).clamp(4, 16);

        // Choose grid_w such that (grid_w + gap) is a multiple of lcm(12, 8) = 24,
        // so both 12-column and 8-column rows divide into exact integer cell widths
        // and align flush on both edges.
        let desired_cell_w_12 = (cell_h as f32 * 1.38).round() as u32;
        let raw_span = 12 * (desired_cell_w_12 + gap);
        let k = raw_span.div_ceil(24);
        let span = 24 * k;
        let grid_w = span - gap;
        let cell_w_12 = 2 * k - gap;
        let cell_w_8 = 3 * k - gap;

        let pad_x = ((40.0 * scale).round() as u32).clamp(16, 96);
        let pad_y = ((36.0 * scale).round() as u32).clamp(16, 88);
        let label_col_w = ((132.0 * scale).round() as u32).clamp(72, 280);
        let grid_x = pad_x + label_col_w;

        Self {
            cell_h,
            cell_w_12,
            cell_w_8,
            gap,
            radius: (cell_h as f32 * 0.15).clamp(3.0, 16.0),
            pad_x,
            pad_y,
            grid_x,
            grid_w,
            header_h: ((46.0 * scale).round() as u32).clamp(24, 100),
            section_title_h: ((26.0 * scale).round() as u32).clamp(16, 60),
            col_header_h: ((22.0 * scale).round() as u32).clamp(14, 50),
            section_gap: ((28.0 * scale).round() as u32).clamp(12, 64),
            sub_gap: ((14.0 * scale).round() as u32).clamp(6, 36),
            show_hex: cell_h >= 36,
            title_px: (20.0 * scale).clamp(11.0, 44.0),
            section_px: (13.0 * scale).clamp(9.0, 28.0),
            row_label_px: (14.0 * scale).clamp(9.0, 30.0),
            col_header_px: (12.0 * scale).clamp(8.5, 26.0),
            hex_px: (12.5 * scale).clamp(9.0, 26.0),
        }
    }

    fn total_width(&self) -> u32 {
        self.grid_x + self.grid_w + self.pad_x
    }

    fn total_height(&self, num_schemes: usize) -> u32 {
        let ramps_h =
            self.section_title_h + self.col_header_h + 9 * self.cell_h + 8 * self.gap;

        let one_scheme_h = self.section_gap
            + self.section_title_h
            + self.col_header_h
            + self.cell_h
            + self.sub_gap
            + self.col_header_h
            + 2 * self.cell_h
            + self.gap;

        self.pad_y * 2
            + self.header_h
            + self.sub_gap
            + ramps_h
            + (num_schemes as u32) * one_scheme_h
    }
}

/// Render the palette as a framed, labeled, anti-aliased table specimen PNG.
pub fn render_palette_table(palette: &GeneratedPalette, cell_height: u32) -> RgbImage {
    let sans = FontRef::try_from_slice(FONT_SANS_BYTES).expect("valid bundled sans font");
    let mono = FontRef::try_from_slice(FONT_MONO_BYTES).expect("valid bundled mono font");

    let theme = SheetTheme::from_palette(palette);
    let layout = Layout::new(cell_height);

    let schemes: Vec<&ThemeScheme> = [&palette.schemes.dark, &palette.schemes.light]
        .into_iter()
        .flatten()
        .collect();

    let width = layout.total_width();
    let height = layout.total_height(schemes.len());

    let mut img = RgbImage::from_pixel(
        width,
        height,
        Rgb([theme.canvas_bg.r, theme.canvas_bg.g, theme.canvas_bg.b]),
    );

    // 1. Minimal top header bar
    let header_y = layout.pad_y;
    let header_mid_y = header_y as f32 + layout.header_h as f32 * 0.42;

    let brand = "ochr";
    draw_text_left(
        &mut img,
        &sans,
        layout.title_px,
        layout.pad_x as f32,
        header_mid_y,
        brand,
        theme.accent,
    );
    let brand_w = measure_text(&sans, layout.title_px, brand);

    let subtitle = format!("  /  {}", palette.meta.source_image);
    draw_text_left(
        &mut img,
        &mono,
        layout.row_label_px,
        layout.pad_x as f32 + brand_w,
        header_mid_y,
        &subtitle,
        theme.fg_muted,
    );

    // Right side of header: compact seed swatches + mode tag
    let right_edge = (width - layout.pad_x) as f32;
    let mode_tag = match (palette.schemes.dark.is_some(), palette.schemes.light.is_some()) {
        (true, true) => "dark + light",
        (true, false) => "dark",
        (false, true) => "light",
        (false, false) => "ramps",
    };
    let tag_w = measure_text(&mono, layout.col_header_px, mode_tag);
    draw_text_left(
        &mut img,
        &mono,
        layout.col_header_px,
        right_edge - tag_w,
        header_mid_y,
        mode_tag,
        theme.fg_muted,
    );

    // Seed indicator dots next to mode tag
    let dot_size = (layout.title_px * 0.72).round().max(8.0);
    let dot_gap = (dot_size * 0.45).round().max(4.0);
    let seed_colors = [
        &palette.seeds.primary,
        &palette.seeds.secondary,
        &palette.seeds.tertiary,
    ];
    let mut dot_x = right_edge - tag_w - dot_gap * 2.5 - dot_size;
    for seed in seed_colors.iter().rev() {
        let srgb = Srgb::new(seed.rgb[0], seed.rgb[1], seed.rgb[2]);
        fill_rounded_rect_with_border(
            &mut img,
            dot_x,
            header_mid_y - dot_size * 0.5,
            dot_size,
            dot_size,
            dot_size * 0.5,
            srgb,
        );
        dot_x -= dot_size + dot_gap;
    }

    // Subtle hairline divider under header
    let divider_y = header_y + layout.header_h - 1;
    draw_hline(
        &mut img,
        layout.pad_x,
        width - layout.pad_x,
        divider_y,
        theme.divider,
    );

    // 2. Tonal Ramps Section
    let mut y = header_y + layout.header_h + layout.sub_gap;

    draw_text_left(
        &mut img,
        &sans,
        layout.section_px,
        layout.pad_x as f32,
        y as f32 + layout.section_title_h as f32 * 0.5,
        "TONAL RAMPS",
        theme.fg_muted,
    );
    y += layout.section_title_h;

    // Column headers: 25 .. 950
    let stop_names: [&str; 12] = RAMP_STOPS.map(|(name, _, _)| name);
    draw_column_headers(
        &mut img,
        &mono,
        &layout,
        y,
        &stop_names,
        layout.cell_w_12,
        theme.fg_muted,
    );
    y += layout.col_header_h;

    let ramp_rows: [(&str, Vec<Srgb>); 9] = [
        ("Neutral", palette.ramps.neutral.srgb_colors()),
        ("Neutral Var", palette.ramps.neutral_variant.srgb_colors()),
        ("Primary", palette.ramps.primary.srgb_colors()),
        ("Secondary", palette.ramps.secondary.srgb_colors()),
        ("Tertiary", palette.ramps.tertiary.srgb_colors()),
        ("Error", palette.ramps.error.srgb_colors()),
        ("Warning", palette.ramps.warning.srgb_colors()),
        ("Success", palette.ramps.success.srgb_colors()),
        ("Info", palette.ramps.info.srgb_colors()),
    ];

    for (idx, (label, colors)) in ramp_rows.iter().enumerate() {
        draw_swatch_row(
            &mut img,
            &sans,
            &mono,
            &layout,
            &theme,
            y,
            label,
            colors,
            layout.cell_w_12,
        );
        y += layout.cell_h;
        if idx + 1 < ramp_rows.len() {
            y += layout.gap;
        }
    }

    // 3. Scheme Sections (Dark / Light)
    for scheme in schemes {
        y += layout.section_gap / 2;
        draw_hline(
            &mut img,
            layout.pad_x,
            width - layout.pad_x,
            y,
            theme.divider,
        );
        y += layout.section_gap - layout.section_gap / 2;

        let section_title = if scheme.polarity == "dark" {
            "DARK SCHEME"
        } else {
            "LIGHT SCHEME"
        };
        draw_text_left(
            &mut img,
            &sans,
            layout.section_px,
            layout.pad_x as f32,
            y as f32 + layout.section_title_h as f32 * 0.5,
            section_title,
            theme.fg_muted,
        );
        y += layout.section_title_h;

        let preview = scheme.preview_rows();

        // Core tokens (12 cols)
        draw_column_headers(
            &mut img,
            &mono,
            &layout,
            y,
            &CORE_HEADERS,
            layout.cell_w_12,
            theme.fg_muted,
        );
        y += layout.col_header_h;

        draw_swatch_row(
            &mut img,
            &sans,
            &mono,
            &layout,
            &theme,
            y,
            "Core",
            &preview.core_12,
            layout.cell_w_12,
        );
        y += layout.cell_h + layout.sub_gap;

        // ANSI-16 (8 cols, flush with 12-col grid)
        draw_column_headers(
            &mut img,
            &mono,
            &layout,
            y,
            &ANSI_HEADERS,
            layout.cell_w_8,
            theme.fg_muted,
        );
        y += layout.col_header_h;

        draw_swatch_row(
            &mut img,
            &sans,
            &mono,
            &layout,
            &theme,
            y,
            "ANSI Normal",
            &preview.ansi_normal_8,
            layout.cell_w_8,
        );
        y += layout.cell_h + layout.gap;

        draw_swatch_row(
            &mut img,
            &sans,
            &mono,
            &layout,
            &theme,
            y,
            "ANSI Bright",
            &preview.ansi_bright_8,
            layout.cell_w_8,
        );
        y += layout.cell_h;
    }

    img
}

/// Render and save the palette table PNG to `path`.
pub fn write_palette_png(
    palette: &GeneratedPalette,
    path: &Path,
    cell_height: u32,
) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| OchrError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    }

    let img = render_palette_table(palette, cell_height);
    img.save(path).map_err(|source| OchrError::PngEncode {
        path: path.to_path_buf(),
        source,
    })
}

fn draw_column_headers(
    img: &mut RgbImage,
    mono: &FontRef<'_>,
    layout: &Layout,
    y: u32,
    headers: &[&str],
    cell_w: u32,
    color: Srgb,
) {
    let mid_y = y as f32 + layout.col_header_h as f32 * 0.45;
    for (i, &label) in headers.iter().enumerate() {
        let cell_x = layout.grid_x + i as u32 * (cell_w + layout.gap);
        let center_x = cell_x as f32 + cell_w as f32 * 0.5;
        draw_text_centered(img, mono, layout.col_header_px, center_x, mid_y, label, color);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_swatch_row(
    img: &mut RgbImage,
    sans: &FontRef<'_>,
    mono: &FontRef<'_>,
    layout: &Layout,
    theme: &SheetTheme,
    y: u32,
    label: &str,
    colors: &[Srgb],
    cell_w: u32,
) {
    let mid_y = y as f32 + layout.cell_h as f32 * 0.5;
    draw_text_left(
        img,
        sans,
        layout.row_label_px,
        layout.pad_x as f32,
        mid_y,
        label,
        theme.fg,
    );

    for (i, &c) in colors.iter().enumerate() {
        let x = layout.grid_x + i as u32 * (cell_w + layout.gap);
        fill_rounded_rect_with_border(
            img,
            x as f32,
            y as f32,
            cell_w as f32,
            layout.cell_h as f32,
            layout.radius,
            c,
        );

        if layout.show_hex {
            let hex = c.to_hex();
            let ink = best_on_color(c, theme.neutral_hue, 7.0);
            // Blend ink slightly toward swatch (88% ink) for refined, non-glaring typography.
            let soft_ink = blend_rgb(c, ink, 0.88);
            draw_text_centered(
                img,
                mono,
                layout.hex_px,
                x as f32 + cell_w as f32 * 0.5,
                mid_y,
                &hex,
                soft_ink,
            );
        }
    }
}

fn draw_hline(img: &mut RgbImage, x0: u32, x1: u32, y: u32, color: Srgb) {
    if y >= img.height() {
        return;
    }
    let end = x1.min(img.width());
    let px = Rgb([color.r, color.g, color.b]);
    for x in x0.min(end)..end {
        img.put_pixel(x, y, px);
    }
}

/// Anti-aliased rounded rectangle with a subtle 1px inner hairline so swatches near the
/// canvas color stay cleanly defined.
fn fill_rounded_rect_with_border(
    img: &mut RgbImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    fill: Srgb,
) {
    let r = radius.min(w * 0.5).min(h * 0.5);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let hx = w * 0.5 - r;
    let hy = h * 0.5 - r;

    // Subtle hairline border: soft light stroke on dark swatches, soft dark stroke on light swatches.
    let lum = fill.relative_luminance();
    let border_tint = if lum < 0.25 {
        Srgb::new(255, 255, 255)
    } else {
        Srgb::new(0, 0, 0)
    };
    let border_strength = if lum < 0.25 { 0.11 } else { 0.09 };

    let x_min = (x.floor() as i32 - 1).max(0) as u32;
    let y_min = (y.floor() as i32 - 1).max(0) as u32;
    let x_max = ((x + w).ceil() as u32 + 1).min(img.width());
    let y_max = ((y + h).ceil() as u32 + 1).min(img.height());

    for py in y_min..y_max {
        let dy = (py as f32 + 0.5 - cy).abs() - hy;
        for px in x_min..x_max {
            let dx = (px as f32 + 0.5 - cx).abs() - hx;
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;

            let coverage = (0.5 - dist).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }

            // Inner 1px hairline ring for dist in [-1.0, 0.0].
            let border_cov = if dist > -1.2 && dist < 0.5 {
                let inner = (dist + 1.2).clamp(0.0, 1.0);
                inner * border_strength
            } else {
                0.0
            };

            let cell_color = if border_cov > 0.0 {
                blend_rgb(fill, border_tint, border_cov)
            } else {
                fill
            };

            let dst = img.get_pixel(px, py);
            let bg = Srgb::new(dst[0], dst[1], dst[2]);
            let out = blend_rgb(bg, cell_color, coverage);
            img.put_pixel(px, py, Rgb([out.r, out.g, out.b]));
        }
    }
}

fn measure_text(font: &FontRef<'_>, px_size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(PxScale::from(px_size));
    let mut width = 0.0_f32;
    let mut prev = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            width += scaled.kern(p, gid);
        }
        width += scaled.h_advance(gid);
        prev = Some(gid);
    }
    width
}

fn draw_text_left(
    img: &mut RgbImage,
    font: &FontRef<'_>,
    px_size: f32,
    x: f32,
    center_y: f32,
    text: &str,
    color: Srgb,
) {
    let scaled = font.as_scaled(PxScale::from(px_size));
    // Visual vertical centering using cap-height approximation (~0.70 * ascent).
    let baseline_y = center_y + scaled.ascent() * 0.36;
    draw_text_at_baseline(img, font, px_size, x, baseline_y, text, color);
}

fn draw_text_centered(
    img: &mut RgbImage,
    font: &FontRef<'_>,
    px_size: f32,
    center_x: f32,
    center_y: f32,
    text: &str,
    color: Srgb,
) {
    let w = measure_text(font, px_size, text);
    draw_text_left(img, font, px_size, center_x - w * 0.5, center_y, text, color);
}

fn draw_text_at_baseline(
    img: &mut RgbImage,
    font: &FontRef<'_>,
    px_size: f32,
    start_x: f32,
    baseline_y: f32,
    text: &str,
    color: Srgb,
) {
    let scaled = font.as_scaled(PxScale::from(px_size));
    let mut cursor_x = start_x;
    let mut prev = None;
    let img_w = img.width() as i32;
    let img_h = img.height() as i32;

    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            cursor_x += scaled.kern(p, gid);
        }

        let glyph = gid.with_scale_and_position(PxScale::from(px_size), point(cursor_x, baseline_y));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                if coverage <= 0.004 {
                    return;
                }
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px >= 0 && px < img_w && py >= 0 && py < img_h {
                    let dst = img.get_pixel(px as u32, py as u32);
                    let bg = Srgb::new(dst[0], dst[1], dst[2]);
                    let out = blend_rgb(bg, color, coverage.clamp(0.0, 1.0));
                    img.put_pixel(px as u32, py as u32, Rgb([out.r, out.g, out.b]));
                }
            });
        }

        cursor_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

fn blend_rgb(bg: Srgb, fg: Srgb, alpha: f32) -> Srgb {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    Srgb {
        r: (bg.r as f32 * inv + fg.r as f32 * a).round() as u8,
        g: (bg.g as f32 * inv + fg.g as f32 * a).round() as u8,
        b: (bg.b as f32 * inv + fg.b as f32 * a).round() as u8,
    }
}
