//! Image resolution metadata (pixels per inch) in the formats the image decoder reads: PNG `pHYs`,
//! JPEG JFIF density or EXIF, TIFF and WebP EXIF resolution tags, and BMP pixels per metre. An image
//! converted to PNG keeps it as a `pHYs` chunk ([`with_png_resolution`]).

use nodalia_raster::{jpeg, png, resolution as physical};

pub use nodalia_raster::png::chunks as png_chunks;
pub use nodalia_raster::resolution::tiff;

/// Is `bytes` a PNG, JPEG, TIFF, WebP or BMP file, the formats [`resolution`] reads?
pub fn reads(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xff, 0xd8])
        || bytes.starts_with(b"II*\0")
        || bytes.starts_with(b"MM\0*")
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
        || bytes.starts_with(b"BM")
}

/// The resolution a PNG, JPEG, TIFF, WebP or BMP file declares as (horizontal, vertical) ppi, each
/// from 1 to 100,000; `None` when it declares none (or only an aspect ratio), and for other files.
pub fn resolution(bytes: &[u8]) -> Option<(f64, f64)> {
    let r = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png::pixels_per_metre(bytes).map(|(x, y)| (physical::from_ppm(x), physical::from_ppm(y)))
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        jpeg_resolution(bytes)
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        tiff(bytes)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        physical::webp(bytes)
    } else if bytes.starts_with(b"BM") {
        physical::bmp(bytes)
    } else {
        None
    };
    r.filter(|(x, y)| [*x, *y].iter().all(|v| v.is_finite() && (1.0..=100_000.0).contains(v)))
}

// Pluma prefers a physical JFIF density. An aspect ratio alone leaves
// room for EXIF, as in CMYK pictures that do not carry JFIF at all.
fn jpeg_resolution(bytes: &[u8]) -> Option<(f64, f64)> {
    let (mut jfif, mut exif) = (None, None);
    for (marker, data) in jpeg::segments(bytes) {
        match marker {
            0xe0 if data.starts_with(b"JFIF\0") => jfif = jpeg::jfif_dpi(data),
            0xe1 => {
                if let Some(ifd) = data.strip_prefix(b"Exif\0\0") {
                    exif = tiff(ifd);
                }
            }
            _ => {}
        }
    }
    jfif.or(exif)
}

/// Pixels per metre for a resolution in pixels per inch (PNG and BMP).
pub fn pixels_per_metre(ppi: f64) -> u32 {
    // Keep the encoder's saturation at the limits of the wire format.
    if ppi.is_nan() {
        return 0;
    }
    physical::to_ppm(ppi).unwrap_or(if ppi >= 1.0 { u32::MAX } else { 1 })
}

/// A complete metric pHYs chunk with the two stored axes and their CRC.
pub fn phys_chunk(x: f64, y: f64) -> Vec<u8> {
    png::density_chunk(pixels_per_metre(x), pixels_per_metre(y)).to_vec()
}

/// Replace all previous density tags only when the framing is complete.
pub fn with_png_resolution(png: &[u8], (x, y): (f64, f64)) -> Vec<u8> {
    png::with_density(png, pixels_per_metre(x), pixels_per_metre(y)).unwrap_or_else(|| png.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_of(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::new(w, h).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    /// The `pHYs` chunk carries the CRC a PNG reader checks, and replaces the one already there.
    #[test]
    fn a_png_takes_its_resolution_and_still_decodes() {
        let png = png_of(4, 3);
        assert_eq!(resolution(&png), None);
        let tagged = with_png_resolution(&png, (300.0, 150.0));
        assert_eq!(resolution(&tagged), Some((300.0, 150.0)));
        let again = with_png_resolution(&tagged, (72.0, 72.0));
        assert_eq!(resolution(&again), Some((72.0, 72.0)), "replaced, not duplicated");
        assert_eq!(again.len(), tagged.len());
        let img = image::load_from_memory(&again).unwrap();
        assert_eq!((img.width(), img.height()), (4, 3));
        // Every PNG ends with this IEND chunk CRC.
        assert!(again.ends_with(b"IEND\xae\x42\x60\x82"));
        assert_eq!(phys_chunk(144.0, 72.0), [0, 0, 0, 9, 112, 72, 89, 115, 0, 0, 22, 37, 0, 0, 11, 19, 1, 212, 176, 133, 166]);
    }

    #[test]
    fn png_density_edits_preserve_pixel_data_and_reject_bad_metadata() {
        let source = png_of(7, 5);
        let mut tagged = with_png_resolution(&source, (300., 150.));
        tagged[50] ^= 1;
        assert_eq!(resolution(&tagged), None);
        let duplicate = phys_chunk(72., 72.);
        tagged.splice(33..33, duplicate);
        let fixed = with_png_resolution(&tagged, (144., 72.));
        assert_eq!(resolution(&fixed), Some((144., 72.)));
        assert_eq!(png_chunks(&fixed).filter(|(k, _)| *k == b"pHYs").count(), 1);
        assert_eq!(fixed[54..], source[33..]);
        for end in 0..source.len() {
            assert_eq!(with_png_resolution(&source[..end], (72., 72.)), &source[..end]);
        }
    }

    #[test]
    fn jpeg_uses_jfif_units_then_falls_back_to_exif() {
        let exif = b"II*\0\x08\0\0\0\x01\0\x1a\x01\x05\0\x01\0\0\0\x1a\0\0\0\0\0\0\0\x2c\x01\0\0\x01\0\0\0";
        let mut file =
            [b"\xff\xd8\xff\xe0\x00\x10JFIF\0\x01\x01\x01\x00\x90\x00\x48\0\0\xff\xe1\x00\x2aExif\0\0".as_slice(), exif, b"\xff\xd9"].concat();
        assert_eq!(resolution(&file), Some((144., 72.)));
        file[13] = 0;
        assert_eq!(resolution(&file), Some((300., 300.)));
        file[13] = 2;
        assert_eq!(resolution(&file), Some((144. * 2.54, 72. * 2.54)));
    }

    /// RIFF chunk `ty` holding `data`, padded to an even length.
    fn riff_chunk(ty: &[u8; 4], len: u32, data: &[u8]) -> Vec<u8> {
        let mut out = [ty.as_slice(), &len.to_le_bytes(), data].concat();
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    fn webp_of(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body = chunks.concat();
        let size = u32::try_from(body.len() + 4).unwrap();
        [b"RIFF".as_slice(), &size.to_le_bytes(), b"WEBP", &body].concat()
    }

    /// A WebP's EXIF chunk is found past an odd-length chunk and its padding byte, and a chunk whose
    /// length runs past the end of the file (up to `u32::MAX`, more than a 32-bit `usize` can add to
    /// an offset) gives no resolution.
    #[test]
    fn a_webp_reads_its_exif_and_rejects_a_chunk_past_the_end() {
        // Little-endian TIFF: two IFD0 entries, XResolution 300/1 at offset 38 and ResolutionUnit inch.
        let mut tiff = b"II*\0".to_vec();
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        for (tag, ty, value) in [(282u16, 5u16, 38u32), (296, 3, 2)] {
            tiff.extend_from_slice(&tag.to_le_bytes());
            tiff.extend_from_slice(&ty.to_le_bytes());
            tiff.extend_from_slice(&1u32.to_le_bytes());
            tiff.extend_from_slice(&value.to_le_bytes());
        }
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(&300u32.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        let exif = [b"Exif\0\0".as_slice(), &tiff].concat();
        let exif_len = u32::try_from(exif.len()).unwrap();
        let ok = webp_of(&[riff_chunk(b"VP8X", 3, &[0, 0, 0]), riff_chunk(b"EXIF", exif_len, &exif)]);
        assert_eq!(resolution(&ok), Some((300.0, 300.0)));

        for len in [u32::MAX, u32::MAX - 7, 1_000] {
            let bad = webp_of(&[riff_chunk(b"VP8X", len, &[0; 10])]);
            assert_eq!(resolution(&bad), None, "chunk length {len}");
        }
    }
}
