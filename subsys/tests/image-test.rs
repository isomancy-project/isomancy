//! Integration tests for the `assets` subsystem's image loading.
//!
//! PNG fixtures are built with the `image` crate (a dev-dependency) and written
//! to the OS temp dir, then read back through [`Image::load`] to exercise the
//! real decode path end-to-end.

use std::path::PathBuf;

use isomancy_subsys::assets::{AssetError, Image};

/// A temp path unique to this process + `name`, so parallel test binaries and
/// reruns don't collide.
fn temp_path(name: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "isomancy-assets-test-{}-{name}",
        std::process::id()
    ));
    path
}

#[test]
fn from_rgba8_accepts_matching_length() {
    // 2x1 image: two RGBA pixels = 8 bytes.
    let img = Image::from_rgba8(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]).unwrap();
    assert_eq!(img.dimensions(), (2, 1));
    assert_eq!(img.width(), 2);
    assert_eq!(img.height(), 1);
    assert_eq!(img.bytes_per_row(), 8);
    assert_eq!(img.pixels().len(), 8);
    assert_eq!(&img.pixels()[..4], &[255, 0, 0, 255]);
}

#[test]
fn from_rgba8_rejects_wrong_length() {
    let err = Image::from_rgba8(2, 2, vec![0; 8]).unwrap_err();
    match err {
        AssetError::Dimensions {
            expected, actual, ..
        } => {
            assert_eq!(expected, 16);
            assert_eq!(actual, 8);
        }
        other => panic!("expected a Dimensions error, got {other:?}"),
    }
}

#[test]
fn load_round_trips_a_png() {
    // Encode a known 2x2 RGBA PNG, then decode it back and check it survives.
    let path = temp_path("round-trip.png");
    let mut buf = image::RgbaImage::new(2, 2);
    buf.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
    buf.put_pixel(1, 0, image::Rgba([0, 255, 0, 255]));
    buf.put_pixel(0, 1, image::Rgba([0, 0, 255, 255]));
    buf.put_pixel(1, 1, image::Rgba([255, 255, 255, 128]));
    buf.save_with_format(&path, image::ImageFormat::Png)
        .unwrap();

    let loaded = Image::load(&path).unwrap();
    assert_eq!(loaded.dimensions(), (2, 2));
    assert_eq!(loaded.pixels().len(), 16);
    // Top-left pixel is the red we wrote (top-left origin, row-major).
    assert_eq!(&loaded.pixels()[..4], &[255, 0, 0, 255]);

    std::fs::remove_file(&path).ok();
}

#[test]
fn load_missing_file_is_io_error() {
    let err = Image::load(temp_path("does-not-exist.png")).unwrap_err();
    assert!(matches!(err, AssetError::Io { .. }), "got {err:?}");
}

#[test]
fn load_garbage_bytes_is_decode_error() {
    let path = temp_path("garbage.png");
    std::fs::write(&path, b"not a real image at all").unwrap();
    let err = Image::load(&path).unwrap_err();
    assert!(matches!(err, AssetError::Decode { .. }), "got {err:?}");
    std::fs::remove_file(&path).ok();
}
