use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum OchrError {
    #[error("failed to load image '{path}': {source}")]
    ImageLoad {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },

    #[error("image '{path}' contains no opaque pixels to analyze")]
    NoOpaquePixels { path: PathBuf },

    #[error("failed to write output file '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to serialize palette JSON: {0}")]
    JsonSerialize(#[from] serde_json::Error),

    #[error("failed to encode palette PNG '{path}': {source}")]
    PngEncode {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },

    #[error("invalid configuration: {0}")]
    InvalidConfig(String),
}

pub type Result<T> = std::result::Result<T, OchrError>;
