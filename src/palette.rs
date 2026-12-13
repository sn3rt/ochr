use std::collections::BTreeMap;

use serde::Serialize;

use crate::color::{
    ColorValue, ContrastPair, Oklch, Srgb, best_on_color, contrast_pair, ensure_contrast,
    harmonize_hue, max_chroma_for_lh, round_to,
};
use crate::extract::{ExtractedClusterJson, ImageStats, PaletteSeeds};

pub const SCHEMA_VERSION: &str = "1.1.0";

/// Ordered 12-step tonal ramp stops from lightest (`25`) to darkest (`950`).
pub const RAMP_STOPS: [(&str, f64, f64); 12] = [
    ("25", 0.985, 0.18),
    ("50", 0.960, 0.30),
    ("100", 0.915, 0.48),
    ("200", 0.840, 0.72),
    ("300", 0.750, 0.90),
    ("400", 0.655, 1.00),
    ("500", 0.560, 1.00),
    ("600", 0.465, 0.95),
    ("700", 0.375, 0.86),
    ("800", 0.290, 0.74),
    ("900", 0.210, 0.58),
    ("950", 0.145, 0.42),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PolarityMode {
    Dark,
    Light,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ContrastLevel {
    Standard,
    High,
}

#[derive(Debug, Clone, Serialize)]
pub struct GenerationConfig {
    pub mode: PolarityMode,
    pub harmonize: f64,
    pub chroma_boost: f64,
    pub contrast: ContrastLevel,
    pub clusters: usize,
}

impl Default for GenerationConfig {
    fn default() -> Self {
        Self {
            mode: PolarityMode::Both,
            harmonize: 0.35,
            chroma_boost: 1.0,
            contrast: ContrastLevel::Standard,
            clusters: 16,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PaletteMeta {
    pub schema_version: &'static str,
    pub generator: &'static str,
    /// The image's file name.
    pub source_image: String,
    /// The image's absolute path, when the palette was made from a file
    /// (`generate_from_image_path`); a theme can point a wallpaper at it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    pub config: GenerationConfig,
    pub image_stats: ImageStats,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeedsJson {
    pub neutral: ColorValue,
    pub neutral_variant: ColorValue,
    pub primary: ColorValue,
    pub secondary: ColorValue,
    pub tertiary: ColorValue,
    pub extracted: Vec<ExtractedClusterJson>,
}

/// Ordered 12-step tonal ramp storing both JSON-friendly map and ordered sRGB values.
#[derive(Debug, Clone)]
pub struct TonalRamp {
    pub stops: Vec<(&'static str, Srgb)>,
}

impl TonalRamp {
    pub fn generate(seed: Oklch) -> Self {
        let stops = RAMP_STOPS
            .iter()
            .map(|&(name, target_l, chroma_factor)| {
                let desired_c = seed.c * chroma_factor;
                let max_c = max_chroma_for_lh(target_l, seed.h);
                let final_c = desired_c.min(max_c * 0.96);
                let srgb = Oklch::new(target_l, final_c, seed.h).to_srgb();
                (name, srgb)
            })
            .collect();
        Self { stops }
    }

    pub fn srgb_colors(&self) -> Vec<Srgb> {
        self.stops.iter().map(|(_, c)| *c).collect()
    }
}

impl Serialize for TonalRamp {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(self.stops.len()))?;
        for (k, c) in &self.stops {
            map.serialize_entry(k, &c.to_color_value())?;
        }
        map.end()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Ramps {
    pub neutral: TonalRamp,
    pub neutral_variant: TonalRamp,
    pub primary: TonalRamp,
    pub secondary: TonalRamp,
    pub tertiary: TonalRamp,
    pub error: TonalRamp,
    pub warning: TonalRamp,
    pub success: TonalRamp,
    pub info: TonalRamp,
}

#[derive(Debug, Clone, Serialize)]
pub struct SurfaceTokens {
    pub background: ColorValue,
    pub surface_dim: ColorValue,
    pub surface: ColorValue,
    pub surface_low: ColorValue,
    pub surface_high: ColorValue,
    pub surface_highest: ColorValue,
    pub surface_tint: ColorValue,
}

#[derive(Debug, Clone, Serialize)]
pub struct ForegroundTokens {
    pub fg: ColorValue,
    pub fg_muted: ColorValue,
    pub fg_subtle: ColorValue,
    pub fg_inverse: ColorValue,
}

#[derive(Debug, Clone, Serialize)]
pub struct BorderTokens {
    pub border: ColorValue,
    pub border_subtle: ColorValue,
    pub border_strong: ColorValue,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccentRole {
    pub base: ColorValue,
    pub hover: ColorValue,
    pub active: ColorValue,
    pub container: ColorValue,
    pub on_base: ColorValue,
    pub on_container: ColorValue,
}

#[derive(Debug, Clone, Serialize)]
pub struct SemanticRole {
    pub base: ColorValue,
    pub container: ColorValue,
    pub on_base: ColorValue,
    pub on_container: ColorValue,
}

#[derive(Debug, Clone, Serialize)]
pub struct SemanticTokens {
    pub error: SemanticRole,
    pub warning: SemanticRole,
    pub success: SemanticRole,
    pub info: SemanticRole,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnsiGroup {
    pub black: ColorValue,
    pub red: ColorValue,
    pub green: ColorValue,
    pub yellow: ColorValue,
    pub blue: ColorValue,
    pub magenta: ColorValue,
    pub cyan: ColorValue,
    pub white: ColorValue,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnsiPalette {
    pub normal: AnsiGroup,
    pub bright: AnsiGroup,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThemeScheme {
    pub polarity: &'static str,
    pub surfaces: SurfaceTokens,
    pub foregrounds: ForegroundTokens,
    pub borders: BorderTokens,
    pub primary: AccentRole,
    pub secondary: AccentRole,
    pub tertiary: AccentRole,
    pub semantic: SemanticTokens,
    pub ansi: AnsiPalette,
    pub contrast: BTreeMap<String, ContrastPair>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Schemes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark: Option<ThemeScheme>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<ThemeScheme>,
}

/// Both polarity schemes always retained for visual previews (never serialized to JSON/Lua).
#[derive(Debug, Clone)]
pub struct PreviewSchemes {
    pub dark: ThemeScheme,
    pub light: ThemeScheme,
}

/// Complete generated palette artifact ready for JSON serialization and PNG rendering.
#[derive(Debug, Clone, Serialize)]
pub struct GeneratedPalette {
    pub meta: PaletteMeta,
    pub seeds: SeedsJson,
    pub ramps: Ramps,
    pub schemes: Schemes,
    #[serde(skip)]
    pub preview: PreviewSchemes,
}

/// Raw sRGB swatches extracted directly from a `ThemeScheme` for PNG table layout.
pub struct SchemePreviewRows {
    pub core_12: [Srgb; 12],
    pub ansi_normal_8: [Srgb; 8],
    pub ansi_bright_8: [Srgb; 8],
}

impl ThemeScheme {
    pub fn preview_rows(&self) -> SchemePreviewRows {
        let to_srgb = |c: &ColorValue| Srgb::new(c.rgb[0], c.rgb[1], c.rgb[2]);
        SchemePreviewRows {
            core_12: [
                to_srgb(&self.surfaces.background),
                to_srgb(&self.surfaces.surface_dim),
                to_srgb(&self.surfaces.surface),
                to_srgb(&self.surfaces.surface_high),
                to_srgb(&self.surfaces.surface_highest),
                to_srgb(&self.borders.border),
                to_srgb(&self.foregrounds.fg_muted),
                to_srgb(&self.foregrounds.fg),
                to_srgb(&self.primary.base),
                to_srgb(&self.secondary.base),
                to_srgb(&self.tertiary.base),
                to_srgb(&self.semantic.error.base),
            ],
            ansi_normal_8: [
                to_srgb(&self.ansi.normal.black),
                to_srgb(&self.ansi.normal.red),
                to_srgb(&self.ansi.normal.green),
                to_srgb(&self.ansi.normal.yellow),
                to_srgb(&self.ansi.normal.blue),
                to_srgb(&self.ansi.normal.magenta),
                to_srgb(&self.ansi.normal.cyan),
                to_srgb(&self.ansi.normal.white),
            ],
            ansi_bright_8: [
                to_srgb(&self.ansi.bright.black),
                to_srgb(&self.ansi.bright.red),
                to_srgb(&self.ansi.bright.green),
                to_srgb(&self.ansi.bright.yellow),
                to_srgb(&self.ansi.bright.blue),
                to_srgb(&self.ansi.bright.magenta),
                to_srgb(&self.ansi.bright.cyan),
                to_srgb(&self.ansi.bright.white),
            ],
        }
    }
}

/// Build the full theme-ready palette from extracted seeds and configuration.
pub fn generate_palette(
    source_image: String,
    seeds: PaletteSeeds,
    config: GenerationConfig,
) -> GeneratedPalette {
    let h_strength = config.harmonize.clamp(0.0, 1.0);
    let boost = config.chroma_boost.clamp(0.5, 2.0);
    let anchor_h = seeds.primary.h;

    // Semantic seeds harmonized toward the image's primary hue.
    let error_seed = Oklch::new(
        0.56,
        (0.185 * boost).clamp(0.12, 0.22),
        harmonize_hue(25.0, anchor_h, h_strength, 16.0),
    );
    let warning_seed = Oklch::new(
        0.72,
        (0.155 * boost).clamp(0.10, 0.19),
        harmonize_hue(78.0, anchor_h, h_strength, 16.0),
    );
    let success_seed = Oklch::new(
        0.62,
        (0.150 * boost).clamp(0.10, 0.18),
        harmonize_hue(148.0, anchor_h, h_strength, 18.0),
    );
    let info_seed = Oklch::new(
        0.60,
        (0.150 * boost).clamp(0.10, 0.19),
        harmonize_hue(242.0, anchor_h, h_strength, 18.0),
    );

    let ramps = Ramps {
        neutral: TonalRamp::generate(seeds.neutral),
        neutral_variant: TonalRamp::generate(seeds.neutral_variant),
        primary: TonalRamp::generate(seeds.primary),
        secondary: TonalRamp::generate(seeds.secondary),
        tertiary: TonalRamp::generate(seeds.tertiary),
        error: TonalRamp::generate(error_seed),
        warning: TonalRamp::generate(warning_seed),
        success: TonalRamp::generate(success_seed),
        info: TonalRamp::generate(info_seed),
    };

    let semantic_seeds = SemanticSeeds {
        error: error_seed,
        warning: warning_seed,
        success: success_seed,
        info: info_seed,
    };

    let dark_scheme = build_scheme(true, &seeds, &semantic_seeds, &config);
    let light_scheme = build_scheme(false, &seeds, &semantic_seeds, &config);

    let dark = match config.mode {
        PolarityMode::Dark | PolarityMode::Both => Some(dark_scheme.clone()),
        PolarityMode::Light => None,
    };

    let light = match config.mode {
        PolarityMode::Light | PolarityMode::Both => Some(light_scheme.clone()),
        PolarityMode::Dark => None,
    };

    let preview = PreviewSchemes {
        dark: dark_scheme,
        light: light_scheme,
    };

    let seeds_json = SeedsJson {
        neutral: seeds.neutral.to_srgb().to_color_value(),
        neutral_variant: seeds.neutral_variant.to_srgb().to_color_value(),
        primary: seeds.primary.to_srgb().to_color_value(),
        secondary: seeds.secondary.to_srgb().to_color_value(),
        tertiary: seeds.tertiary.to_srgb().to_color_value(),
        extracted: seeds.extracted.iter().take(12).map(|c| c.to_json()).collect(),
    };

    let meta = PaletteMeta {
        schema_version: SCHEMA_VERSION,
        generator: "ochr",
        source_image,
        source_path: None,
        config: GenerationConfig {
            harmonize: round_to(h_strength, 3),
            chroma_boost: round_to(boost, 3),
            ..config
        },
        image_stats: seeds.stats,
    };

    GeneratedPalette {
        meta,
        seeds: seeds_json,
        ramps,
        schemes: Schemes { dark, light },
        preview,
    }
}

struct SemanticSeeds {
    error: Oklch,
    warning: Oklch,
    success: Oklch,
    info: Oklch,
}

struct ContrastTargets {
    fg: f64,
    fg_muted: f64,
    fg_subtle: f64,
    accent_on_bg: f64,
    on_accent: f64,
    ansi_on_bg: f64,
    ansi_bright_black: f64,
}

impl ContrastTargets {
    fn for_level(level: ContrastLevel) -> Self {
        match level {
            ContrastLevel::Standard => Self {
                fg: 10.5,
                fg_muted: 5.0,
                fg_subtle: 3.1,
                accent_on_bg: 4.5,
                on_accent: 4.5,
                ansi_on_bg: 4.5,
                ansi_bright_black: 3.0,
            },
            ContrastLevel::High => Self {
                fg: 13.5,
                fg_muted: 7.0,
                fg_subtle: 4.5,
                accent_on_bg: 6.0,
                on_accent: 7.0,
                ansi_on_bg: 5.5,
                ansi_bright_black: 4.0,
            },
        }
    }
}

fn build_scheme(
    is_dark: bool,
    seeds: &PaletteSeeds,
    sem: &SemanticSeeds,
    config: &GenerationConfig,
) -> ThemeScheme {
    let targets = ContrastTargets::for_level(config.contrast);
    let n_h = seeds.neutral.h;
    let n_c = seeds.neutral.c;
    let nv_h = seeds.neutral_variant.h;
    let nv_c = seeds.neutral_variant.c;

    // 1. Surfaces
    let (bg, s_dim, s_base, s_low, s_high, s_highest, s_tint) = if is_dark {
        (
            Oklch::new(0.145, n_c * 0.9, n_h).to_srgb(),
            Oklch::new(0.120, n_c * 0.9, n_h).to_srgb(),
            Oklch::new(0.178, n_c * 0.95, n_h).to_srgb(),
            Oklch::new(0.160, n_c * 0.95, n_h).to_srgb(),
            Oklch::new(0.218, n_c * 1.05, n_h).to_srgb(),
            Oklch::new(0.262, n_c * 1.15, n_h).to_srgb(),
            Oklch::new(0.205, (nv_c * 1.1).clamp(0.012, 0.045), seeds.primary.h).to_srgb(),
        )
    } else {
        (
            Oklch::new(0.975, n_c * 0.65, n_h).to_srgb(),
            Oklch::new(0.942, n_c * 0.80, n_h).to_srgb(),
            Oklch::new(0.990, n_c * 0.45, n_h).to_srgb(),
            Oklch::new(0.960, n_c * 0.72, n_h).to_srgb(),
            Oklch::new(0.925, n_c * 0.88, n_h).to_srgb(),
            Oklch::new(0.890, n_c * 0.95, n_h).to_srgb(),
            Oklch::new(0.938, (nv_c * 0.8).clamp(0.010, 0.032), seeds.primary.h).to_srgb(),
        )
    };

    // 2. Foregrounds (contrast-verified against background)
    let prefer_lighter = is_dark;
    let fg = ensure_contrast(
        Oklch::new(if is_dark { 0.925 } else { 0.205 }, n_c * 0.6, n_h),
        bg,
        targets.fg,
        prefer_lighter,
    );
    let fg_muted = ensure_contrast(
        Oklch::new(if is_dark { 0.745 } else { 0.445 }, nv_c * 0.75, nv_h),
        bg,
        targets.fg_muted,
        prefer_lighter,
    );
    let fg_subtle = ensure_contrast(
        Oklch::new(if is_dark { 0.585 } else { 0.545 }, nv_c * 0.7, nv_h),
        bg,
        targets.fg_subtle,
        prefer_lighter,
    );
    let fg_inverse = if is_dark {
        Oklch::new(0.16, n_c * 0.7, n_h).to_srgb()
    } else {
        Oklch::new(0.96, n_c * 0.5, n_h).to_srgb()
    };

    // 3. Borders
    let (border, border_subtle, border_strong) = if is_dark {
        (
            Oklch::new(0.325, nv_c * 0.95, nv_h).to_srgb(),
            Oklch::new(0.245, nv_c * 0.80, nv_h).to_srgb(),
            Oklch::new(0.455, nv_c * 1.05, nv_h).to_srgb(),
        )
    } else {
        (
            Oklch::new(0.815, nv_c * 0.85, nv_h).to_srgb(),
            Oklch::new(0.885, nv_c * 0.65, nv_h).to_srgb(),
            Oklch::new(0.665, nv_c * 0.95, nv_h).to_srgb(),
        )
    };

    // 4. Accents
    let primary_srgb = build_accent_role(seeds.primary, is_dark, bg, n_h, &targets);
    let secondary_srgb = build_accent_role(seeds.secondary, is_dark, bg, n_h, &targets);
    let tertiary_srgb = build_accent_role(seeds.tertiary, is_dark, bg, n_h, &targets);

    // 5. Semantic roles
    let error_srgb = build_semantic_role(sem.error, is_dark, bg, n_h, &targets);
    let warning_srgb = build_semantic_role(sem.warning, is_dark, bg, n_h, &targets);
    let success_srgb = build_semantic_role(sem.success, is_dark, bg, n_h, &targets);
    let info_srgb = build_semantic_role(sem.info, is_dark, bg, n_h, &targets);

    // 6. Harmonized ANSI-16 terminal colors
    let ansi_srgb = build_ansi_palette(is_dark, bg, seeds, config, &targets);

    // 7. Contrast verification map
    let mut contrast = BTreeMap::new();
    contrast.insert("fg_on_bg".into(), contrast_pair(fg, bg));
    contrast.insert("fg_on_surface".into(), contrast_pair(fg, s_base));
    contrast.insert("fg_muted_on_bg".into(), contrast_pair(fg_muted, bg));
    contrast.insert("fg_subtle_on_bg".into(), contrast_pair(fg_subtle, bg));

    contrast.insert("primary_on_bg".into(), contrast_pair(primary_srgb.base, bg));
    contrast.insert(
        "on_primary_on_primary".into(),
        contrast_pair(primary_srgb.on_base, primary_srgb.base),
    );
    contrast.insert(
        "on_primary_container".into(),
        contrast_pair(primary_srgb.on_container, primary_srgb.container),
    );
    contrast.insert(
        "secondary_on_bg".into(),
        contrast_pair(secondary_srgb.base, bg),
    );
    contrast.insert(
        "tertiary_on_bg".into(),
        contrast_pair(tertiary_srgb.base, bg),
    );

    contrast.insert("error_on_bg".into(), contrast_pair(error_srgb.base, bg));
    contrast.insert("warning_on_bg".into(), contrast_pair(warning_srgb.base, bg));
    contrast.insert("success_on_bg".into(), contrast_pair(success_srgb.base, bg));
    contrast.insert("info_on_bg".into(), contrast_pair(info_srgb.base, bg));

    for (name, c) in [
        ("ansi_red_on_bg", ansi_srgb.normal[1]),
        ("ansi_green_on_bg", ansi_srgb.normal[2]),
        ("ansi_yellow_on_bg", ansi_srgb.normal[3]),
        ("ansi_blue_on_bg", ansi_srgb.normal[4]),
        ("ansi_magenta_on_bg", ansi_srgb.normal[5]),
        ("ansi_cyan_on_bg", ansi_srgb.normal[6]),
        ("ansi_bright_black_on_bg", ansi_srgb.bright[0]),
    ] {
        contrast.insert(name.into(), contrast_pair(c, bg));
    }

    ThemeScheme {
        polarity: if is_dark { "dark" } else { "light" },
        surfaces: SurfaceTokens {
            background: bg.to_color_value(),
            surface_dim: s_dim.to_color_value(),
            surface: s_base.to_color_value(),
            surface_low: s_low.to_color_value(),
            surface_high: s_high.to_color_value(),
            surface_highest: s_highest.to_color_value(),
            surface_tint: s_tint.to_color_value(),
        },
        foregrounds: ForegroundTokens {
            fg: fg.to_color_value(),
            fg_muted: fg_muted.to_color_value(),
            fg_subtle: fg_subtle.to_color_value(),
            fg_inverse: fg_inverse.to_color_value(),
        },
        borders: BorderTokens {
            border: border.to_color_value(),
            border_subtle: border_subtle.to_color_value(),
            border_strong: border_strong.to_color_value(),
        },
        primary: primary_srgb.into_json(),
        secondary: secondary_srgb.into_json(),
        tertiary: tertiary_srgb.into_json(),
        semantic: SemanticTokens {
            error: error_srgb.into_json(),
            warning: warning_srgb.into_json(),
            success: success_srgb.into_json(),
            info: info_srgb.into_json(),
        },
        ansi: ansi_srgb.into_json(),
        contrast,
    }
}

struct AccentRoleSrgb {
    base: Srgb,
    hover: Srgb,
    active: Srgb,
    container: Srgb,
    on_base: Srgb,
    on_container: Srgb,
}

impl AccentRoleSrgb {
    fn into_json(self) -> AccentRole {
        AccentRole {
            base: self.base.to_color_value(),
            hover: self.hover.to_color_value(),
            active: self.active.to_color_value(),
            container: self.container.to_color_value(),
            on_base: self.on_base.to_color_value(),
            on_container: self.on_container.to_color_value(),
        }
    }
}

fn build_accent_role(
    seed: Oklch,
    is_dark: bool,
    bg: Srgb,
    neutral_h: f64,
    targets: &ContrastTargets,
) -> AccentRoleSrgb {
    let target_l = if is_dark { 0.72 } else { 0.48 };
    let base = ensure_contrast(
        Oklch::new(target_l, seed.c, seed.h),
        bg,
        targets.accent_on_bg,
        is_dark,
    );
    let base_lch = base.to_oklch();

    let hover = Oklch::new(
        if is_dark {
            (base_lch.l + 0.055).min(0.95)
        } else {
            (base_lch.l - 0.055).max(0.12)
        },
        base_lch.c * 1.04,
        seed.h,
    )
    .to_srgb();

    let active = Oklch::new(
        if is_dark {
            (base_lch.l - 0.045).max(0.15)
        } else {
            (base_lch.l - 0.105).max(0.10)
        },
        base_lch.c * 0.96,
        seed.h,
    )
    .to_srgb();

    let container = if is_dark {
        Oklch::new(0.285, (seed.c * 0.58).min(0.095), seed.h).to_srgb()
    } else {
        Oklch::new(0.905, (seed.c * 0.42).min(0.075), seed.h).to_srgb()
    };

    let on_base = best_on_color(base, neutral_h, targets.on_accent);
    let on_container = ensure_contrast(
        Oklch::new(
            if is_dark { 0.90 } else { 0.24 },
            (seed.c * 0.50).min(0.08),
            seed.h,
        ),
        container,
        targets.on_accent,
        is_dark,
    );

    AccentRoleSrgb {
        base,
        hover,
        active,
        container,
        on_base,
        on_container,
    }
}

struct SemanticRoleSrgb {
    base: Srgb,
    container: Srgb,
    on_base: Srgb,
    on_container: Srgb,
}

impl SemanticRoleSrgb {
    fn into_json(self) -> SemanticRole {
        SemanticRole {
            base: self.base.to_color_value(),
            container: self.container.to_color_value(),
            on_base: self.on_base.to_color_value(),
            on_container: self.on_container.to_color_value(),
        }
    }
}

fn build_semantic_role(
    seed: Oklch,
    is_dark: bool,
    bg: Srgb,
    neutral_h: f64,
    targets: &ContrastTargets,
) -> SemanticRoleSrgb {
    let target_l = if is_dark { 0.72 } else { 0.48 };
    let base = ensure_contrast(
        Oklch::new(target_l, seed.c, seed.h),
        bg,
        targets.accent_on_bg,
        is_dark,
    );

    let container = if is_dark {
        Oklch::new(0.275, (seed.c * 0.55).min(0.09), seed.h).to_srgb()
    } else {
        Oklch::new(0.915, (seed.c * 0.40).min(0.07), seed.h).to_srgb()
    };

    let on_base = best_on_color(base, neutral_h, targets.on_accent);
    let on_container = ensure_contrast(
        Oklch::new(
            if is_dark { 0.90 } else { 0.24 },
            (seed.c * 0.55).min(0.09),
            seed.h,
        ),
        container,
        targets.on_accent,
        is_dark,
    );

    SemanticRoleSrgb {
        base,
        container,
        on_base,
        on_container,
    }
}

struct AnsiSrgb {
    normal: [Srgb; 8],
    bright: [Srgb; 8],
}

impl AnsiSrgb {
    fn into_json(self) -> AnsiPalette {
        let group = |arr: [Srgb; 8]| AnsiGroup {
            black: arr[0].to_color_value(),
            red: arr[1].to_color_value(),
            green: arr[2].to_color_value(),
            yellow: arr[3].to_color_value(),
            blue: arr[4].to_color_value(),
            magenta: arr[5].to_color_value(),
            cyan: arr[6].to_color_value(),
            white: arr[7].to_color_value(),
        };
        AnsiPalette {
            normal: group(self.normal),
            bright: group(self.bright),
        }
    }
}

fn build_ansi_palette(
    is_dark: bool,
    bg: Srgb,
    seeds: &PaletteSeeds,
    config: &GenerationConfig,
    targets: &ContrastTargets,
) -> AnsiSrgb {
    let h_strength = config.harmonize.clamp(0.0, 1.0);
    let boost = config.chroma_boost.clamp(0.5, 2.0);
    let anchor_h = seeds.primary.h;
    let n_h = seeds.neutral.h;
    let n_c = seeds.neutral.c;

    // Canonical ANSI chromatic hues: red, green, yellow, blue, magenta, cyan.
    let canonical_hues = [25.0, 145.0, 88.0, 255.0, 325.0, 200.0];
    let normal_l = if is_dark { 0.69 } else { 0.48 };
    let bright_l = if is_dark { 0.79 } else { 0.56 };

    let normal_c_base = if seeds.stats.is_monochrome {
        0.095
    } else {
        (0.145 * boost).clamp(0.10, 0.20)
    };
    let bright_c_base = if seeds.stats.is_monochrome {
        0.115
    } else {
        (0.168 * boost).clamp(0.11, 0.22)
    };

    let (black_n, black_b, white_n, white_b) = if is_dark {
        (
            Oklch::new(0.255, n_c, n_h).to_srgb(),
            ensure_contrast(
                Oklch::new(0.520, n_c * 1.1, n_h),
                bg,
                targets.ansi_bright_black,
                true,
            ),
            ensure_contrast(Oklch::new(0.840, n_c * 0.6, n_h), bg, 8.0, true),
            ensure_contrast(Oklch::new(0.950, n_c * 0.4, n_h), bg, 12.0, true),
        )
    } else {
        (
            ensure_contrast(Oklch::new(0.220, n_c * 0.8, n_h), bg, 10.0, false),
            ensure_contrast(
                Oklch::new(0.520, n_c * 1.0, n_h),
                bg,
                targets.ansi_bright_black,
                false,
            ),
            Oklch::new(0.855, n_c * 0.7, n_h).to_srgb(),
            Oklch::new(0.955, n_c * 0.4, n_h).to_srgb(),
        )
    };

    let mut normal = [black_n; 8];
    let mut bright = [black_b; 8];
    normal[7] = white_n;
    bright[7] = white_b;

    for (idx, &canon_h) in canonical_hues.iter().enumerate() {
        let h = harmonize_hue(canon_h, anchor_h, h_strength, 20.0);
        // Yellow naturally sits brighter in Oklch to avoid looking muddy olive.
        let l_n = if idx == 2 {
            if is_dark { 0.78 } else { 0.50 }
        } else {
            normal_l
        };
        let l_b = if idx == 2 {
            if is_dark { 0.86 } else { 0.58 }
        } else {
            bright_l
        };

        normal[idx + 1] = ensure_contrast(
            Oklch::new(l_n, normal_c_base, h),
            bg,
            targets.ansi_on_bg,
            is_dark,
        );
        bright[idx + 1] = ensure_contrast(
            Oklch::new(l_b, bright_c_base, h),
            bg,
            targets.ansi_on_bg,
            is_dark,
        );
    }

    AnsiSrgb { normal, bright }
}
