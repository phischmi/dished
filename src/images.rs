//! Recipe photos as files in `<data>/images`, thumbnails in
//! `<data>/images/thumbs`.
//!
//! The browser scales uploads down before sending them (see
//! `static/app.js`); photos from an Instagram export arrive as they are.
//! Only JPEG, PNG and WebP are accepted, recognised by their first bytes.
//! The thumbnail is a JPEG of at most [`THUMB_SIDE`] pixels, turned upright
//! according to the photo's EXIF orientation.

use std::{io::Cursor, path::PathBuf};

use anyhow::{Context, Result, bail};
use image::{DynamicImage, ImageDecoder, ImageReader, codecs::jpeg::JpegEncoder};

use crate::util::random_token;

/// Upper limit for one photo.
pub const MAX_BYTES: usize = 25 * 1024 * 1024;
/// Longest side of a thumbnail in pixels.
pub const THUMB_SIDE: u32 = 640;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    Png,
    Webp,
}

impl Format {
    pub fn sniff(b: &[u8]) -> Option<Format> {
        if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Format::Jpeg)
        } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Format::Png)
        } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
            Some(Format::Webp)
        } else {
            None
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Format::Jpeg => "jpg",
            Format::Png => "png",
            Format::Webp => "webp",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Format::Jpeg => "image/jpeg",
            Format::Png => "image/png",
            Format::Webp => "image/webp",
        }
    }

    fn from_ext(ext: &str) -> Option<Format> {
        match ext {
            "jpg" => Some(Format::Jpeg),
            "png" => Some(Format::Png),
            "webp" => Some(Format::Webp),
            _ => None,
        }
    }
}

/// File names we create: 22 random URL-safe characters plus extension.
/// Anything else (paths, dots, other extensions) is rejected.
pub fn valid_name(name: &str) -> Option<Format> {
    let (stem, ext) = name.split_once('.')?;
    (stem.len() == 22
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then(|| Format::from_ext(ext))
    .flatten()
}

/// A stored photo: original file and thumbnail (both plain file names).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub file: String,
    pub thumb: String,
}

#[derive(Clone)]
pub struct Images {
    dir: PathBuf,
}

/// Decode, turn upright and shrink to a JPEG thumbnail.
fn make_thumb(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()
        .context("unknown image format")?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).context("decoding image")?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    let thumb = img.thumbnail(THUMB_SIDE, THUMB_SIDE).to_rgb8();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 80)
        .encode_image(&thumb)
        .context("encoding thumbnail")?;
    Ok(out)
}

impl Images {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn thumb_dir(&self) -> PathBuf {
        self.dir.join("thumbs")
    }

    pub async fn ensure_dir(&self) -> Result<()> {
        tokio::fs::create_dir_all(self.thumb_dir())
            .await
            .with_context(|| format!("creating {}", self.thumb_dir().display()))
    }

    /// Store a photo with its thumbnail.
    pub async fn save(&self, bytes: Vec<u8>) -> Result<Stored> {
        if bytes.len() > MAX_BYTES {
            bail!("photo too large");
        }
        let Some(fmt) = Format::sniff(&bytes) else {
            bail!("not a JPEG, PNG or WebP image");
        };
        self.ensure_dir().await?;
        let (bytes, thumb) = tokio::task::spawn_blocking(move || {
            let t = make_thumb(&bytes);
            (bytes, t)
        })
        .await?;
        let thumb = thumb?;
        let stem = random_token(16);
        let file = format!("{stem}.{}", fmt.ext());
        let thumb_name = format!("{stem}.jpg");
        tokio::fs::write(self.dir.join(&file), &bytes)
            .await
            .context("writing photo")?;
        tokio::fs::write(self.thumb_dir().join(&thumb_name), &thumb)
            .await
            .context("writing thumbnail")?;
        Ok(Stored {
            file,
            thumb: thumb_name,
        })
    }

    /// Read a stored photo; `None` for unknown or invalid names.
    pub async fn load(&self, name: &str) -> Option<(Vec<u8>, Format)> {
        let fmt = valid_name(name)?;
        let bytes = tokio::fs::read(self.dir.join(name)).await.ok()?;
        Some((bytes, fmt))
    }

    /// Read a thumbnail (always JPEG).
    pub async fn load_thumb(&self, name: &str) -> Option<Vec<u8>> {
        (valid_name(name)? == Format::Jpeg).then_some(())?;
        tokio::fs::read(self.thumb_dir().join(name)).await.ok()
    }

    /// Remove photos and their thumbnails. Missing files are fine.
    pub async fn remove(&self, stored: &[Stored]) {
        for s in stored {
            for path in [
                valid_name(&s.file).map(|_| self.dir.join(&s.file)),
                valid_name(&s.thumb).map(|_| self.thumb_dir().join(&s.thumb)),
            ]
            .into_iter()
            .flatten()
            {
                if let Err(e) = tokio::fs::remove_file(&path).await
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    tracing::warn!(file = %path.display(), error = %e, "could not remove photo");
                }
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A real 40×20 JPEG, for tests that need a decodable photo.
    pub fn sample_jpeg() -> Vec<u8> {
        let img = image::RgbImage::from_fn(40, 20, |x, _| image::Rgb([x as u8 * 6, 120, 60]));
        let mut out = Vec::new();
        JpegEncoder::new(&mut out).encode_image(&img).unwrap();
        out
    }

    #[test]
    fn names_are_strict() {
        assert_eq!(valid_name("abcdefghijklmnopqrstuv.jpg"), Some(Format::Jpeg));
        assert_eq!(
            valid_name("abcdefghijklmnopqrst-_.webp"),
            Some(Format::Webp)
        );
        assert_eq!(valid_name("abcdefghijklmnopqrstu.jpg"), None);
        assert_eq!(valid_name("abcdefghijklmnopqrstuv.jpg.png"), None);
        assert_eq!(valid_name("../../etc/passwd"), None);
        assert_eq!(valid_name("abcdefghijklmnopqrstuv.svg"), None);
    }

    #[test]
    fn sniff_formats() {
        assert_eq!(Format::sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(Format::Jpeg));
        assert_eq!(Format::sniff(b"\x89PNG\r\n\x1a\n...."), Some(Format::Png));
        assert_eq!(Format::sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some(Format::Webp));
        assert_eq!(Format::sniff(b"<svg"), None);
    }

    #[tokio::test]
    async fn save_makes_a_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let imgs = Images::new(dir.path().join("images"));
        let s = imgs.save(sample_jpeg()).await.unwrap();
        assert!(valid_name(&s.file).is_some());
        let thumb = imgs.load_thumb(&s.thumb).await.unwrap();
        assert_eq!(Format::sniff(&thumb), Some(Format::Jpeg));
        assert!(imgs.save(b"<svg/>".to_vec()).await.is_err());
        // Broken JPEG: recognised by its header, but not decodable.
        assert!(imgs.save(vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2]).await.is_err());
        imgs.remove(std::slice::from_ref(&s)).await;
        assert!(imgs.load(&s.file).await.is_none());
        assert!(imgs.load_thumb(&s.thumb).await.is_none());
    }
}
