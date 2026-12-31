//! Decode static PNG, BMP and QOI samples and embedded profiles in Foundation. The renderer,
//! File › Open and Place, SVG import, and embedded and linked images read their pixels with
//! [`decode_image`] and [`decode_within`], and size them from their header with [`decoded_layout`].

/// Decoded pixels, as stored and as the image crate gave them, and the ICC profile the file embeds.
pub type DecodedImage = (image::DynamicImage, Option<Vec<u8>>);

// BMP and QOI expand into their final RGB or RGBA allocation. Other BMP
// variants (including embedded profiles) stay on the compatibility path.
pub(super) fn bitmap(
    format: nodalia_image_codecs::Format,
    bytes: &[u8],
) -> Result<Option<nodalia_raster::decode::Decoder<'_>>, nodalia_image_codecs::CodecError> {
    use nodalia_image_codecs::Format;
    use nodalia_raster::decode::{Decoder, Error};
    let reader = match format {
        Format::Bmp => Decoder::bmp(bytes),
        Format::Qoi => Decoder::qoi(bytes),
        _ => return Ok(None),
    };
    match reader {
        Ok(d) => Ok(Some(d)),
        Err(Error::Unsupported) => Ok(None),
        Err(e) => Err(bitmap_error(format, e)),
    }
}

fn bitmap_error(format: nodalia_image_codecs::Format, error: nodalia_raster::decode::Error) -> nodalia_image_codecs::CodecError {
    use nodalia_image_codecs::CodecError;
    match error {
        nodalia_raster::decode::Error::Limit => CodecError::LimitExceeded(format!("{format:?} samples exceed the image allowance")),
        _ => CodecError::Malformed { format, message: "invalid bitmap header or pixel data".into() },
    }
}

/// `bytes` decoded as `format` within `allowance` bytes, the pixels as stored (not turned
/// upright) and as the image crate gave them ([`dynamic`]), with the ICC profile the file embeds.
/// The renderer, File › Open and Place, SVG import, and embedded and linked images read images
/// with it.
pub fn decode_image(format: nodalia_image_codecs::Format, bytes: &[u8], allowance: u64) -> Result<DecodedImage, nodalia_image_codecs::CodecError> {
    if let Some(reader) = bitmap(format, bytes)? {
        use image::{DynamicImage, ImageBuffer};
        let (w, h) = reader.dimensions();
        let data = reader.samples8(allowance).map_err(|e| bitmap_error(format, e))?;
        let img = if reader.layout() == nodalia_raster::encode::Layout::Rgb {
            ImageBuffer::from_raw(w, h, data).map(DynamicImage::ImageRgb8)
        } else {
            ImageBuffer::from_raw(w, h, data).map(DynamicImage::ImageRgba8)
        };
        return img.map(|image| (image, None)).ok_or_else(|| bitmap_error(format, nodalia_raster::decode::Error::Invalid));
    }
    if format == nodalia_image_codecs::Format::Png {
        use nodalia_image_codecs::CodecError;
        use nodalia_raster::png::decode::{Decoder, Error};
        let problem = |error| match error {
            Error::Limit => CodecError::LimitExceeded("PNG samples exceed the image allowance".into()),
            _ => CodecError::Malformed { format, message: "invalid PNG samples or chunk sequence".into() },
        };
        match Decoder::new(bytes, u64::MAX, allowance) {
            Ok(reader) => {
                let budget = allowance.min(8 << 20) as usize;
                let profile = if reader.has_icc() { nodalia_raster::png::color::hints(bytes).icc(budget) } else { None };
                // Keep the existing metadata policy for a nonstandard or very large
                // profile. Do not silently drop it on a successful pixel decode.
                if !reader.has_icc() || profile.is_some() {
                    return static_png(&reader).map(|pixels| (pixels, profile)).map_err(problem);
                }
            }
            Err(Error::Unsupported) => {}
            Err(e) => return Err(problem(e)),
        }
    }
    let opts = nodalia_image_codecs::DecodeOptions {
        limits: nodalia_image_codecs::Limits { max_width: u32::MAX, max_height: u32::MAX, max_pixels: u64::MAX, max_alloc: allowance },
        keep_orientation: true,
    };
    let mut img = nodalia_image_codecs::decode_as_with(format, bytes, &opts)?;
    let icc = img.icc.take();
    let img = dynamic(img).ok_or_else(|| nodalia_image_codecs::CodecError::InvalidImage("the decoded samples don't fit the image".into()))?;
    Ok((img, icc))
}

/// `bytes` decoded within `max` bytes, counted as the file's samples and as RGBA (#1717), the
/// pixels as stored and as the image crate gave them, with the ICC profile the file embeds.
/// Image blobs read their pixels with it. `Ok(None)` when they would take more than `max` as
/// samples or as RGBA (the header alone decides; the pixels are not read). `Err` when the bytes
/// aren't an image the decoder reads, including a file whose header fits the allowance but whose
/// pixels can't be decoded (a cut-short file, or one the decoder refuses as a decompression bomb).
pub fn decode_within(bytes: &[u8], max: u64) -> Result<Option<DecodedImage>, nodalia_image_codecs::CodecError> {
    let format = nodalia_image_codecs::detect(bytes).ok_or(nodalia_image_codecs::CodecError::UnknownFormat)?;
    let (w, h, per_pixel) =
        decoded_layout(bytes, format).ok_or_else(|| nodalia_image_codecs::CodecError::InvalidImage("the image's size can't be read".into()))?;
    let pixels = u64::from(w) * u64::from(h);
    if pixels.saturating_mul(per_pixel) > max || pixels.saturating_mul(4) > max {
        return Ok(None);
    }
    decode_image(format, bytes, max).map(Some)
}

/// A decoded image as the image crate's: 8- and 16-bit gray, gray and alpha, RGB and RGBA as they
/// are, 32-bit float RGB and RGBA as they are, anything else as 8-bit RGBA.
fn dynamic(img: nodalia_image_codecs::Image) -> Option<image::DynamicImage> {
    use image::{DynamicImage as D, ImageBuffer as B};
    use nodalia_image_codecs::{ChannelLayout as L, SampleType as S};
    let (w, h) = img.dimensions();
    Some(match (img.layout(), img.sample_type()) {
        (L::Gray, S::U8) => D::ImageLuma8(B::from_raw(w, h, img.into_data())?),
        (L::GrayA, S::U8) => D::ImageLumaA8(B::from_raw(w, h, img.into_data())?),
        (L::Rgb, S::U8) => D::ImageRgb8(B::from_raw(w, h, img.into_data())?),
        (L::Rgba, S::U8) => D::ImageRgba8(B::from_raw(w, h, img.into_data())?),
        (layout @ (L::Gray | L::GrayA | L::Rgb | L::Rgba), S::U16) => {
            let v = img.to_u16_samples()?;
            match layout {
                L::Gray => D::ImageLuma16(B::from_raw(w, h, v)?),
                L::GrayA => D::ImageLumaA16(B::from_raw(w, h, v)?),
                L::Rgb => D::ImageRgb16(B::from_raw(w, h, v)?),
                _ => D::ImageRgba16(B::from_raw(w, h, v)?),
            }
        }
        _ => D::ImageRgba8(B::from_raw(w, h, img.to_rgba8())?),
    })
}

/// The image's size and the bytes a pixel of it takes decoded ([`decode_as`]), read from its
/// header: palettes as RGB (RGBA with a transparent entry; GIF frames always RGBA), bitmaps as 8-bit
/// gray, 16-bit samples as two bytes. A PNG whose header alone is there is read from its `IHDR`;
/// a format whose header says only its size (TGA, ICO and the like) counts RGBA.
pub fn decoded_layout(bytes: &[u8], format: nodalia_image_codecs::Format) -> Option<(u32, u32, u64)> {
    use nodalia_image_codecs::{Format as F, RasterColorType as T};
    if let Some(d) = bitmap(format, bytes).ok()? {
        let (w, h) = d.dimensions();
        return Some((w, h, d.bytes_per_pixel()));
    }
    // A PNG's tRNS can add a complete alpha sample, even for RGB16.
    // Keep the existing probes below for APNG and header-only estimates.
    if format == F::Png
        && let Ok(h) = nodalia_raster::png::decode::header(bytes)
    {
        return Some((h.width, h.height, h.bytes_per_pixel()));
    }
    if let Some(i) = nodalia_image_codecs::inspect_raster(bytes).ok().flatten() {
        let deep = i.bits_per_sample > 8 && i.color_type != T::Indexed;
        let channels = match i.color_type {
            _ if format == F::Gif => 4,
            T::Indexed => 3 + u64::from(i.transparent_index.is_some()),
            T::Bitmap => 1,
            _ => u64::from(i.channels.max(1)),
        };
        return Some((i.width, i.height, channels * if deep { 2 } else { 1 }));
    }
    if format != F::Png {
        return crate::header_size(bytes).map(|(w, h)| (w, h, 4));
    }
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let be = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let (depth, color) = (*bytes.get(24)?, *bytes.get(25)?);
    let channels: u64 = match color {
        0 => 1,
        2 | 3 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    Some((be(16)?, be(20)?, channels * if depth == 16 { 2 } else { 1 }))
}

// ImageBuffer takes ownership of the final samples. A 16-bit image
// never needs a second image-sized allocation for endian conversion.
fn static_png(reader: &nodalia_raster::png::decode::Decoder<'_>) -> Result<image::DynamicImage, nodalia_raster::png::decode::Error> {
    use image::{DynamicImage as D, ImageBuffer};
    use nodalia_raster::{encode::Layout, png::decode::Error};
    let (w, h) = reader.dimensions();
    macro_rules! wrap {
        ($image:ident,$read:ident) => {
            ImageBuffer::from_raw(w, h, reader.$read()?).map(D::$image).ok_or(Error::Invalid)
        };
    }
    match (reader.is_16_bit(), reader.layout()) {
        (false, Layout::Gray) => wrap!(ImageLuma8, samples8),
        (false, Layout::GrayAlpha) => wrap!(ImageLumaA8, samples8),
        (false, Layout::Rgb) => wrap!(ImageRgb8, samples8),
        (false, Layout::Rgba) => wrap!(ImageRgba8, samples8),
        (true, Layout::Gray) => wrap!(ImageLuma16, samples16),
        (true, Layout::GrayAlpha) => wrap!(ImageLumaA16, samples16),
        (true, Layout::Rgb) => wrap!(ImageRgb16, samples16),
        (true, Layout::Rgba) => wrap!(ImageRgba16, samples16),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodalia_image_codecs::{CodecError, Format};
    use nodalia_raster::encode::{Color, Layout, samples16};

    #[test]
    fn bitmap_placement_keeps_native_channels_and_enforces_both_limits() {
        let rgb = [11, 12, 13, 1, 2, 3];
        let bmp = nodalia_raster::bmp::indexed(2, 1, &[1, 0], &[[1, 2, 3], [11, 12, 13]]).unwrap();
        let qoi = nodalia_raster::qoi::samples8(2, 1, Layout::Rgb, &rgb).unwrap();
        for (f, data) in [(Format::Bmp, bmp), (Format::Qoi, qoi)] {
            assert_eq!(decoded_layout(&data, f), Some((2, 1, 3)));
            assert_eq!(decode_image(f, &data, 6).unwrap().0.as_bytes(), rgb);
            assert!(matches!(decode_image(f, &data, 5), Err(CodecError::LimitExceeded(_))));
            assert!(decode_within(&data, 7).unwrap().is_none());
            assert_eq!(decode_within(&data, 8).unwrap().unwrap().0.as_bytes(), rgb);
            assert!(decode_image(f, &data[..data.len() - 1], 8).is_err());
        }
        let rgba = [77, 99, 12, 0, 20, 40, 60, 128];
        let bmp = nodalia_raster::bmp::samples8(2, 1, Layout::Rgba, &rgba).unwrap();
        assert_eq!(decoded_layout(&bmp, Format::Bmp), Some((2, 1, 4)));
        assert_eq!(decode_image(Format::Bmp, &bmp, 8).unwrap().0.as_bytes(), rgba);
    }

    #[test]
    fn png_keeps_the_embedded_profile_beside_native_samples() {
        let icc = b"embedded profile fixture";
        let color = Color::Profile { icc, cicp: [12, 13, 0, 1] };
        let bytes = samples16(1, 1, Layout::Rgb, &[2, 259, 65534], color).unwrap();
        let (img, profile) = decode_image(Format::Png, &bytes, 4096).unwrap();
        assert_eq!(profile.as_deref(), Some(icc.as_slice()));
        assert_eq!(img.as_rgb16().unwrap().as_raw(), &[2, 259, 65534]);
    }

    #[test]
    fn png_transparency_key_counts_a_full_16_bit_alpha_sample() {
        let mut bytes = samples16(2, 1, Layout::Rgb, &[1, 259, 0x1234, 1, 259, 0x1235], Color::Untagged).unwrap();
        // One transparent truecolour key with a precomputed CRC.
        bytes.splice(33..33, b"\0\0\0\x06tRNS\0\x01\x01\x03\x12\x34\xb0\x7c\x73\x7b".iter().copied());
        assert_eq!(decoded_layout(&bytes, Format::Png), Some((2, 1, 8)));
        assert!(decode_within(&bytes, 15).unwrap().is_none());
        let (img, _) = decode_within(&bytes, 16).unwrap().unwrap();
        assert_eq!(img.as_rgba16().unwrap().as_raw(), &[1, 259, 0x1234, 0, 1, 259, 0x1235, 65535]);
    }

    #[test]
    fn png_native_samples_and_exact_allowance() {
        let levels = [1, 0, 511, 65535, 65534, 64];
        let bytes = samples16(3, 1, Layout::GrayAlpha, &levels, Color::Untagged).unwrap();
        let (img, icc) = decode_image(Format::Png, &bytes, 12).unwrap();
        assert_eq!(img.as_luma_alpha16().unwrap().as_raw(), &levels);
        assert!(icc.is_none());
        assert!(matches!(decode_image(Format::Png, &bytes, 11), Err(CodecError::LimitExceeded(_))));
        // The entire pixel stream survives this truncation. A second,
        // permissive reader must not silently accept the missing IEND.
        assert!(matches!(decode_image(Format::Png, &bytes[..bytes.len() - 12], 12), Err(CodecError::Malformed { .. })));
    }
}
