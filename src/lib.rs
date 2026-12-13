pub mod color;
pub mod error;
pub mod extract;
pub mod output;
pub mod palette;

use std::path::Path;

use error::Result;
use extract::analyze_image_path;
use palette::{GeneratedPalette, GenerationConfig, generate_palette};

/// High-level helper to load an image and produce a complete `GeneratedPalette`.
pub fn generate_from_image_path(
    input_path: &Path,
    config: GenerationConfig,
) -> Result<GeneratedPalette> {
    let seeds = analyze_image_path(input_path, config.clusters, config.chroma_boost)?;
    let source_name = input_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| input_path.to_string_lossy().into_owned());

    // Absolute, so the path still means the same file wherever the palette is
    // read from. Falls back to the path as given if it can't be resolved.
    let source_path = std::fs::canonicalize(input_path)
        .unwrap_or_else(|_| input_path.to_path_buf())
        .to_string_lossy()
        .into_owned();

    let mut palette = generate_palette(source_name, seeds, config);
    palette.meta.source_path = Some(source_path);
    Ok(palette)
}
