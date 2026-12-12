use std::fs;
use std::path::Path;

use image::{Rgb, RgbImage};

use crate::color::Srgb;
use crate::error::{OchrError, Result};
use crate::palette::GeneratedPalette;

/// Collect all ordered rows of swatches for the compact palette table PNG.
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

/// Render the palette as a clean edge-to-edge table of color rows and columns.
pub fn render_palette_table(palette: &GeneratedPalette, cell_height: u32) -> RgbImage {
    let cell_h = cell_height.max(8);
    let rows = collect_table_rows(palette);

    // Every row has either 12 or 8 cells; snapping width to a multiple of lcm(12, 8) = 24
    // guarantees exact integer cell widths with zero gaps or overflow on every row.
    let target_width = cell_h * 12;
    let width = target_width.div_ceil(24) * 24;
    let height = cell_h * rows.len() as u32;

    let mut img = RgbImage::new(width, height);

    for (row_idx, row) in rows.iter().enumerate() {
        let cols = row.len() as u32;
        if cols == 0 {
            continue;
        }
        let y0 = row_idx as u32 * cell_h;
        let y1 = y0 + cell_h;

        for (col_idx, &color) in row.iter().enumerate() {
            let x0 = (col_idx as u32 * width) / cols;
            let x1 = ((col_idx as u32 + 1) * width) / cols;
            let px = Rgb([color.r, color.g, color.b]);

            for y in y0..y1 {
                for x in x0..x1 {
                    img.put_pixel(x, y, px);
                }
            }
        }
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
