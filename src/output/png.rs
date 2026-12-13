use std::fs;
use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::{Rgb, RgbImage};

use crate::color::{ColorValue, Srgb, best_on_color};
use crate::error::{OchrError, Result};
use crate::palette::{GeneratedPalette, ThemeScheme};

const FONT_SANS_BYTES: &[u8] = include_bytes!("../../assets/fonts/OpenSans-Semibold.ttf");
const FONT_MONO_BYTES: &[u8] = include_bytes!("../../assets/fonts/LiberationMono-Regular.ttf");

/// Collect all ordered rows of swatches (9 ramps + dark scheme + light scheme).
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

    for scheme in [&palette.preview.dark, &palette.preview.light] {
        let preview = scheme.preview_rows();
        rows.push(preview.core_12.to_vec());
        rows.push(preview.ansi_normal_8.to_vec());
        rows.push(preview.ansi_bright_8.to_vec());
    }

    rows
}

struct Layout {
    ramp_h: u32,
    scheme_h: u32,
    cell_w_12: u32,
    cell_w_8: u32,
    gap: u32,
    ramp_gap: u32,
    radius: f32,
    ramp_radius: f32,
    pad_x: u32,
    pad_y: u32,
    block_gap: u32,
    grid_x: u32,
    grid_w: u32,
    show_hex: bool,
    label_px: f32,
    hex_px: f32,
}

impl Layout {
    fn new(cell_size: u32) -> Self {
        let base = cell_size.max(16);
        let scale = base as f32 / 64.0;

        let scheme_h = ((base as f32 * 0.78).round() as u32).max(16);
        let ramp_h = ((base as f32 * 0.44).round() as u32).max(10);
        let gap = ((base as f32 * 0.0625).round() as u32).clamp(2, 10);
        let ramp_gap = ((base as f32 * 0.047).round() as u32).clamp(2, 8);

        // Snap (grid_w + gap) to a multiple of lcm(12, 8) = 24 so 12-col and 8-col
        // rows divide into exact integer widths and align flush on both edges.
        let desired_cell_w_12 = (base as f32 * 1.25).round() as u32;
        let raw_span = 12 * (desired_cell_w_12 + gap);
        let k = raw_span.div_ceil(24);
        let span = 24 * k;
        let grid_w = span - gap;
        let cell_w_12 = 2 * k - gap;
        let cell_w_8 = 3 * k - gap;

        let pad_x = ((24.0 * scale).round() as u32).clamp(12, 64);
        let pad_y = ((20.0 * scale).round() as u32).clamp(10, 56);
        let block_gap = ((16.0 * scale).round() as u32).clamp(8, 44);
        let label_col_w = ((96.0 * scale).round() as u32).clamp(54, 220);
        let grid_x = pad_x + label_col_w;

        Self {
            ramp_h,
            scheme_h,
            cell_w_12,
            cell_w_8,
            gap,
            ramp_gap,
            radius: (base as f32 * 0.075).clamp(2.0, 10.0),
            ramp_radius: (base as f32 * 0.047).clamp(1.5, 6.0),
            pad_x,
            pad_y,
            block_gap,
            grid_x,
            grid_w,
            show_hex: scheme_h >= 28,
            label_px: (12.5 * scale).clamp(8.5, 26.0),
            hex_px: (11.5 * scale).clamp(8.0, 24.0),
        }
    }

    fn total_width(&self) -> u32 {
        self.grid_x + self.grid_w + self.pad_x
    }

    fn dark_band_height(&self) -> u32 {
        let ramps_h = 9 * self.ramp_h + 8 * self.ramp_gap;
        let scheme_rows_h = 3 * self.scheme_h + 2 * self.gap;
        self.pad_y + ramps_h + self.block_gap + scheme_rows_h + self.pad_y
    }

    fn light_band_height(&self) -> u32 {
        let scheme_rows_h = 3 * self.scheme_h + 2 * self.gap;
        self.pad_y + scheme_rows_h + self.pad_y
    }

    fn total_height(&self) -> u32 {
        self.dark_band_height() + self.light_band_height()
    }
}

/// Render a minimal, tight palette table PNG showing the 9 tonal ramps plus both
/// dark (on dark background) and light (on light background) schemes.
pub fn render_palette_table(palette: &GeneratedPalette, cell_size: u32) -> RgbImage {
    let sans = FontRef::try_from_slice(FONT_SANS_BYTES).expect("valid bundled sans font");
    let mono = FontRef::try_from_slice(FONT_MONO_BYTES).expect("valid bundled mono font");

    let layout = Layout::new(cell_size);
    let width = layout.total_width();
    let dark_h = layout.dark_band_height();
    let total_h = layout.total_height();

    let to_srgb = |c: &ColorValue| Srgb::new(c.rgb[0], c.rgb[1], c.rgb[2]);
    let dark = &palette.preview.dark;
    let light = &palette.preview.light;

    let dark_bg = to_srgb(&dark.surfaces.background);
    let light_bg = to_srgb(&light.surfaces.background);
    let dark_fg = to_srgb(&dark.foregrounds.fg);
    let dark_muted = to_srgb(&dark.foregrounds.fg_muted);
    let light_fg = to_srgb(&light.foregrounds.fg);
    let light_muted = to_srgb(&light.foregrounds.fg_muted);
    let neutral_hue = palette.seeds.neutral.oklch.h;

    let mut img = RgbImage::from_pixel(width, total_h, Rgb([dark_bg.r, dark_bg.g, dark_bg.b]));

    // Fill the bottom band with the light scheme's real background.
    let light_px = Rgb([light_bg.r, light_bg.g, light_bg.b]);
    for y in dark_h..total_h {
        for x in 0..width {
            img.put_pixel(x, y, light_px);
        }
    }

    // 1. Tight tonal ramps (no hex inside cells)
    let mut y = layout.pad_y;
    let ramp_rows: [(&str, Vec<Srgb>); 9] = [
        ("neutral", palette.ramps.neutral.srgb_colors()),
        ("neutral var", palette.ramps.neutral_variant.srgb_colors()),
        ("primary", palette.ramps.primary.srgb_colors()),
        ("secondary", palette.ramps.secondary.srgb_colors()),
        ("tertiary", palette.ramps.tertiary.srgb_colors()),
        ("error", palette.ramps.error.srgb_colors()),
        ("warning", palette.ramps.warning.srgb_colors()),
        ("success", palette.ramps.success.srgb_colors()),
        ("info", palette.ramps.info.srgb_colors()),
    ];

    for (idx, (label, colors)) in ramp_rows.iter().enumerate() {
        draw_row(
            &mut img,
            &sans,
            &mono,
            &layout,
            y,
            layout.ramp_h,
            layout.cell_w_12,
            layout.ramp_radius,
            label,
            dark_muted,
            colors,
            false,
            neutral_hue,
        );
        y += layout.ramp_h;
        if idx + 1 < ramp_rows.len() {
            y += layout.ramp_gap;
        }
    }

    // 2. Dark scheme rows on dark background
    y += layout.block_gap;
    draw_scheme_rows(
        &mut img,
        &sans,
        &mono,
        &layout,
        y,
        "dark",
        dark,
        dark_fg,
        dark_muted,
        neutral_hue,
    );

    // 3. Light scheme rows on light background
    let light_y = dark_h + layout.pad_y;
    draw_scheme_rows(
        &mut img,
        &sans,
        &mono,
        &layout,
        light_y,
        "light",
        light,
        light_fg,
        light_muted,
        neutral_hue,
    );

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

#[allow(clippy::too_many_arguments)]
fn draw_scheme_rows(
    img: &mut RgbImage,
    sans: &FontRef<'_>,
    mono: &FontRef<'_>,
    layout: &Layout,
    start_y: u32,
    core_label: &str,
    scheme: &ThemeScheme,
    primary_label_color: Srgb,
    secondary_label_color: Srgb,
    neutral_hue: f64,
) {
    let preview = scheme.preview_rows();
    let mut y = start_y;

    draw_row(
        img,
        sans,
        mono,
        layout,
        y,
        layout.scheme_h,
        layout.cell_w_12,
        layout.radius,
        core_label,
        primary_label_color,
        &preview.core_12,
        layout.show_hex,
        neutral_hue,
    );
    y += layout.scheme_h + layout.gap;

    draw_row(
        img,
        sans,
        mono,
        layout,
        y,
        layout.scheme_h,
        layout.cell_w_8,
        layout.radius,
        "ansi",
        secondary_label_color,
        &preview.ansi_normal_8,
        layout.show_hex,
        neutral_hue,
    );
    y += layout.scheme_h + layout.gap;

    draw_row(
        img,
        sans,
        mono,
        layout,
        y,
        layout.scheme_h,
        layout.cell_w_8,
        layout.radius,
        "bright",
        secondary_label_color,
        &preview.ansi_bright_8,
        layout.show_hex,
        neutral_hue,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_row(
    img: &mut RgbImage,
    sans: &FontRef<'_>,
    mono: &FontRef<'_>,
    layout: &Layout,
    y: u32,
    row_h: u32,
    cell_w: u32,
    radius: f32,
    label: &str,
    label_color: Srgb,
    colors: &[Srgb],
    draw_hex: bool,
    neutral_hue: f64,
) {
    let mid_y = y as f32 + row_h as f32 * 0.5;
    draw_text_left(
        img,
        sans,
        layout.label_px,
        layout.pad_x as f32,
        mid_y,
        label,
        label_color,
    );

    for (i, &c) in colors.iter().enumerate() {
        let x = layout.grid_x + i as u32 * (cell_w + layout.gap);
        fill_rounded_rect_with_border(
            img,
            x as f32,
            y as f32,
            cell_w as f32,
            row_h as f32,
            radius,
            c,
        );

        if draw_hex {
            let hex = c.to_hex();
            let ink = best_on_color(c, neutral_hue, 7.0);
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

/// Anti-aliased rounded rectangle with a subtle 1px inner hairline so swatches matching
/// the canvas background remain crisply visible.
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

    let lum = fill.relative_luminance();
    let border_tint = if lum < 0.25 {
        Srgb::new(255, 255, 255)
    } else {
        Srgb::new(0, 0, 0)
    };
    let border_strength = if lum < 0.25 { 0.10 } else { 0.08 };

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

            let border_cov = if dist > -1.1 && dist < 0.5 {
                (dist + 1.1).clamp(0.0, 1.0) * border_strength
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
    let baseline_y = center_y + scaled.ascent() * 0.35;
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
