use std::fs;
use std::path::Path;

use crate::error::{OchrError, Result};
use crate::palette::GeneratedPalette;

/// Serialize the palette to JSON and write it to `path`.
pub fn write_palette_json(
    palette: &GeneratedPalette,
    path: &Path,
    compact: bool,
) -> Result<()> {
    let serialized = if compact {
        serde_json::to_string(palette)?
    } else {
        serde_json::to_string_pretty(palette)?
    };

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| OchrError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    }

    fs::write(path, format!("{serialized}\n")).map_err(|source| OchrError::Io {
        path: path.to_path_buf(),
        source,
    })
}
