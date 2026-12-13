use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};

use ochr::error::{OchrError, Result};
use ochr::generate_from_image_path;
use ochr::output::json::write_palette_json;
use ochr::output::lua::write_palette_lua;
use ochr::output::png::write_palette_png;
use ochr::palette::{ContrastLevel, GenerationConfig, PolarityMode};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliMode {
    Dark,
    Light,
    Both,
}

impl From<CliMode> for PolarityMode {
    fn from(value: CliMode) -> Self {
        match value {
            CliMode::Dark => PolarityMode::Dark,
            CliMode::Light => PolarityMode::Light,
            CliMode::Both => PolarityMode::Both,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliContrast {
    Standard,
    High,
}

impl From<CliContrast> for ContrastLevel {
    fn from(value: CliContrast) -> Self {
        match value {
            CliContrast::Standard => ContrastLevel::Standard,
            CliContrast::High => ContrastLevel::High,
        }
    }
}

/// Advanced perceptual image-to-palette generator for theme engines.
#[derive(Debug, Parser)]
#[command(name = "ochr", version, about)]
struct Cli {
    /// Input image file (PNG, JPEG, WebP, BMP, GIF).
    input: PathBuf,

    /// Output JSON file path (defaults to `<input_stem>.palette.json`).
    #[arg(short = 'o', long = "output")]
    output: Option<PathBuf>,

    /// Output PNG table file path (defaults to `<input_stem>.palette.png`).
    #[arg(short = 'p', long = "png")]
    png: Option<PathBuf>,

    /// Also write the palette as a Lua module (`return`s a table) to this path.
    #[arg(short = 'l', long = "lua")]
    lua: Option<PathBuf>,

    /// Skip writing the JSON output file.
    #[arg(long)]
    no_json: bool,

    /// Skip writing the PNG palette table.
    #[arg(long)]
    no_png: bool,

    /// Polarity scheme(s) to generate.
    #[arg(short = 'm', long, value_enum, default_value_t = CliMode::Both)]
    mode: CliMode,

    /// Strength of hue harmonization for semantic & ANSI colors toward the image primary hue (0.0..=1.0).
    #[arg(long, default_value_t = 0.35)]
    harmonize: f64,

    /// Saturation/chroma multiplier for extracted accents (0.5..=2.0).
    #[arg(long, default_value_t = 1.0)]
    chroma_boost: f64,

    /// Minimum WCAG contrast preset for foregrounds, accents, and ANSI colors.
    #[arg(long, value_enum, default_value_t = CliContrast::Standard)]
    contrast: CliContrast,

    /// Number of Oklab K-means clusters used during image color extraction (4..=32).
    #[arg(long, default_value_t = 16)]
    clusters: usize,

    /// Row height in pixels for the generated palette PNG table (8..=512).
    #[arg(long, default_value_t = 64)]
    cell_size: u32,

    /// Write minified JSON instead of pretty-printed JSON.
    #[arg(long)]
    compact: bool,
}

fn run(cli: Cli) -> Result<()> {
    if !(0.0..=1.0).contains(&cli.harmonize) {
        return Err(OchrError::InvalidConfig(format!(
            "--harmonize must be within 0.0..=1.0 (got {})",
            cli.harmonize
        )));
    }
    if !(0.5..=2.0).contains(&cli.chroma_boost) {
        return Err(OchrError::InvalidConfig(format!(
            "--chroma-boost must be within 0.5..=2.0 (got {})",
            cli.chroma_boost
        )));
    }
    if !(4..=32).contains(&cli.clusters) {
        return Err(OchrError::InvalidConfig(format!(
            "--clusters must be within 4..=32 (got {})",
            cli.clusters
        )));
    }
    if !(8..=512).contains(&cli.cell_size) {
        return Err(OchrError::InvalidConfig(format!(
            "--cell-size must be within 8..=512 (got {})",
            cli.cell_size
        )));
    }

    let config = GenerationConfig {
        mode: cli.mode.into(),
        harmonize: cli.harmonize,
        chroma_boost: cli.chroma_boost,
        contrast: cli.contrast.into(),
        clusters: cli.clusters,
    };

    let palette = generate_from_image_path(&cli.input, config)?;

    let stem = cli
        .input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "palette".to_string());

    if !cli.no_json {
        let json_path = cli
            .output
            .unwrap_or_else(|| PathBuf::from(format!("{stem}.palette.json")));
        write_palette_json(&palette, &json_path, cli.compact)?;
        println!("JSON palette -> {}", json_path.display());
    }

    if let Some(lua_path) = &cli.lua {
        write_palette_lua(&palette, lua_path)?;
        println!("Lua palette  -> {}", lua_path.display());
    }

    if !cli.no_png {
        let png_path = cli
            .png
            .unwrap_or_else(|| PathBuf::from(format!("{stem}.palette.png")));
        write_palette_png(&palette, &png_path, cli.cell_size)?;
        println!("PNG table    -> {}", png_path.display());
    }

    println!(
        "Seeds: primary={} secondary={} tertiary={} (suggested mode: {})",
        palette.seeds.primary.hex,
        palette.seeds.secondary.hex,
        palette.seeds.tertiary.hex,
        palette.meta.image_stats.suggested_mode,
    );

    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
