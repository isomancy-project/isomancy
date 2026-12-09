//! Decoded, CPU-side image sources - the pixels a renderer uploads to the GPU.
//!
//! Layer 1 (`assets`) knows nothing about `wgpu`: it decodes a file on disk into
//! a plain [`Image`] (RGBA8, row-major, top-left origin), and the renderer turns
//! that into a GPU texture. Decoding is delegated to the `image` crate (PNG only
//! for now - see the crate charter); everything the renderer needs to build a
//! `wgpu::Texture` - dimensions plus tightly-packed bytes - is exposed here.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

/// A decoded RGBA8 image held in main memory.
///
/// The pixels are row-major from the top-left, four bytes per pixel in
/// `R, G, B, A` order, with no row padding - so [`pixels`](Image::pixels) is
/// exactly `width * height * 4` bytes. That is the layout `wgpu` wants for a
/// texture upload, so the renderer can copy [`pixels`](Image::pixels) straight
/// into a texture of [`dimensions`](Image::dimensions).
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Image {
    /// Load and decode an image file from disk into RGBA8.
    ///
    /// Reads the bytes at `path`, then decodes them - the format is inferred
    /// from the file *contents*, not its extension. Any source color format is
    /// converted to RGBA8.
    ///
    /// # Errors
    /// - [`AssetError::Io`] if the file cannot be read.
    /// - [`AssetError::Decode`] if the bytes are not a supported image.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, AssetError> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|source| AssetError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let decoded = ::image::load_from_memory(&bytes).map_err(|source| AssetError::Decode {
            path: path.to_path_buf(),
            source,
        })?;
        let rgba = decoded.to_rgba8();
        let (width, height) = rgba.dimensions();
        // The decoder guarantees the buffer matches its reported dimensions, so
        // the `width * height * 4` invariant holds by construction here.
        Ok(Self {
            width,
            height,
            pixels: rgba.into_raw(),
        })
    }

    /// Wrap raw RGBA8 pixels already in memory - procedurally generated, or
    /// decoded elsewhere.
    ///
    /// # Errors
    /// [`AssetError::Dimensions`] if `pixels.len()` is not `width * height * 4`.
    pub fn from_rgba8(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, AssetError> {
        let expected = width as usize * height as usize * 4;
        if pixels.len() != expected {
            return Err(AssetError::Dimensions {
                width,
                height,
                expected,
                actual: pixels.len(),
            });
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// `(width, height)` in pixels.
    #[must_use]
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The RGBA8 bytes, tightly packed - `width * height * 4` long.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Bytes per row - `width * 4`. Convenient for a `wgpu` texture upload's
    /// `bytes_per_row`.
    #[must_use]
    pub fn bytes_per_row(&self) -> u32 {
        self.width * 4
    }
}

/// A terse `Debug` that reports the pixel buffer's size rather than dumping
/// every byte (a modest sprite is already thousands of them).
impl fmt::Debug for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Image")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("pixels", &format_args!("[{} bytes]", self.pixels.len()))
            .finish()
    }
}

/// Something went wrong loading an asset.
#[derive(Debug)]
#[non_exhaustive]
pub enum AssetError {
    /// The file could not be read from disk.
    Io {
        /// The path that failed to read.
        path: PathBuf,
        /// The underlying I/O error.
        source: std::io::Error,
    },
    /// The file's bytes could not be decoded as a supported image.
    Decode {
        /// The path whose contents failed to decode.
        path: PathBuf,
        /// The underlying decode error from the `image` crate.
        source: ::image::ImageError,
    },
    /// Raw pixels handed to [`Image::from_rgba8`] did not match
    /// `width * height * 4`.
    Dimensions {
        /// The claimed width.
        width: u32,
        /// The claimed height.
        height: u32,
        /// The byte count the dimensions imply.
        expected: usize,
        /// The byte count actually supplied.
        actual: usize,
    },
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetError::Io { path, .. } => {
                write!(f, "failed to read asset `{}`", path.display())
            }
            AssetError::Decode { path, .. } => {
                write!(f, "failed to decode image `{}`", path.display())
            }
            AssetError::Dimensions {
                width,
                height,
                expected,
                actual,
            } => write!(
                f,
                "pixel buffer of {actual} bytes does not match a \
                 {width}x{height} RGBA8 image ({expected} bytes)"
            ),
        }
    }
}

impl Error for AssetError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            AssetError::Io { source, .. } => Some(source),
            AssetError::Decode { source, .. } => Some(source),
            AssetError::Dimensions { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
