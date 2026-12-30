//! Blocking image operations for the background executor. The UI only sees small,
//! static PNGs, regardless of the source image format or number of frames.
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{BufWriter, Cursor, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ImageFormat, ImageReader, Limits, RgbaImage};

use crate::model::uid;

pub(crate) const MAX_BYTES: u64 = 24 * 1024 * 1024;
const CACHE_BYTES: u64 = 256 * 1024 * 1024;
const CACHE_FILES: usize = 2048;
const THUMB: (u32, u32) = (300, 450);

pub(crate) fn private_dir(dir: &Path) -> Result<()> {
    DirBuilder::new().mode(0o700).recursive(true).create(dir)?;
    ensure!(dir.symlink_metadata()?.is_dir(), "Expected a local folder");
    Ok(())
}

pub(crate) fn read_regular(path: &Path, max: u64) -> Result<Vec<u8>> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "Expected a regular file"
    );
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "Expected a regular file");
    ensure!(meta.len() <= max, "File is too large");
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(max + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= max, "File is too large");
    Ok(bytes)
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    glib::compute_checksum_for_data(glib::ChecksumType::Sha256, bytes)
        .expect("GLib provides SHA-256")
        .into()
}

pub(crate) fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    bounded_decode(bytes, (4096, 4096), 96 * 1024 * 1024)
}

fn bounded_decode(bytes: &[u8], size: (u32, u32), budget: u64) -> Result<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    ensure!(
        matches!(
            reader.format(),
            Some(
                ImageFormat::Png
                    | ImageFormat::Jpeg
                    | ImageFormat::WebP
                    | ImageFormat::Gif
                    | ImageFormat::Tiff
            )
        ),
        "Choose a PNG, JPEG, WebP, GIF or TIFF cover"
    );
    let mut limits = Limits::default();
    limits.max_image_width = Some(size.0);
    limits.max_image_height = Some(size.1);
    limits.max_alloc = Some(budget);
    reader.limits(limits);
    let image = reader.decode().context("Cannot decode this cover")?;
    ensure!(image.width() > 0 && image.height() > 0, "Empty cover");
    Ok(image)
}

fn write_png(image: DynamicImage, path: &Path, size: (u32, u32)) -> Result<RgbaImage> {
    let image = if image.width() > size.0 || image.height() > size.1 {
        image.thumbnail(size.0, size.1)
    } else {
        image
    };
    let pixels = image.into_rgba8();
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    let mut writer = BufWriter::new(file);
    let result = (|| -> Result<RgbaImage> {
        pixels.write_to(&mut writer, ImageFormat::Png)?;
        writer.flush()?;
        if size != THUMB {
            writer.get_ref().sync_all()?;
        }
        Ok(pixels)
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

/// A user cover gets its own immutable name and stays independent of the source.
pub fn copy_cover(path: &Path, data_dir: &Path) -> Result<PathBuf> {
    store_cover(decode(&read_regular(path, MAX_BYTES)?)?, data_dir)
}

pub(crate) fn store_cover(image: DynamicImage, data_dir: &Path) -> Result<PathBuf> {
    let covers = data_dir.join("covers");
    private_dir(&covers)?;
    let path = covers.join(format!("{}.png", uid()));
    // An incompressible RGBA PNG of this size fits under the encoded-file limit.
    write_png(image, &path, (1800, 2700))?;
    Ok(path)
}

/// A changed source file generates a new key, even if the timestamp was preserved.
pub fn thumbnail(path: &Path, cache_dir: &Path) -> Result<PathBuf> {
    cached(path, cache_dir).map(|(file, _)| file)
}

/// Return the decoded RGBA buffer directly to the renderer. No second open or
/// decode on the hot path, and no unbounded decoder on potentially stale data.
pub fn load_thumbnail(path: &Path, cache_dir: &Path) -> Result<RgbaImage> {
    cached(path, cache_dir).map(|(_, pixels)| pixels)
}

fn cached(path: &Path, cache_dir: &Path) -> Result<(PathBuf, RgbaImage)> {
    let bytes = read_regular(path, MAX_BYTES)?;
    let dir = cache_dir.join("thumbs-v1");
    private_dir(&dir)?;
    let path = dir.join(format!("{}.png", digest(&bytes)));
    if let Ok(png) = read_regular(&path, 1024 * 1024)
        && png.starts_with(b"\x89PNG\r\n\x1a\n")
        && let Ok(image) = bounded_decode(&png, THUMB, 4 * 1024 * 1024)
    {
        return Ok((path, image.into_rgba8()));
    }
    // Parallel requests for the same art never see each other's partial results.
    let tmp = dir.join(uid());
    let pixels = write_png(decode(&bytes)?, &tmp, THUMB)?;
    if let Err(error) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(tmp);
        return Err(error.into());
    }
    static WRITES: AtomicUsize = AtomicUsize::new(0);
    if WRITES.fetch_add(1, Ordering::Relaxed).is_multiple_of(32) {
        let _ = prune(&dir, &path);
    }
    Ok((path, pixels))
}

// Only consider our own generated file names. Cleanup is best-effort and runs
// periodically on cache misses so a warm scroll never scans the directory.
fn prune(dir: &Path, keep: &Path) -> Result<()> {
    let mut entries = Vec::new();
    let mut bytes = 0u64;
    for entry in fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        if path == keep
            || path.extension().is_none_or(|ext| ext != "png")
            || !path.file_stem().is_some_and(|stem| {
                stem.len() == 64 && stem.as_encoded_bytes().iter().all(u8::is_ascii_hexdigit)
            })
        {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            entries.push((meta.modified().ok(), meta.len(), path));
            bytes = bytes.saturating_add(meta.len());
        }
    }
    entries.sort_unstable();
    let mut total = entries.len() + 1;
    bytes = bytes.saturating_add(File::open(keep)?.metadata()?.len());
    for (_, len, path) in entries {
        if total <= CACHE_FILES && bytes <= CACHE_BYTES {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total -= 1;
            bytes -= len;
        }
    }
    Ok(())
}
