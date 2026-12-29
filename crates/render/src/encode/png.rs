//! A PNG writer for raster exports: 8-bit RGBA (RGB when every pixel is opaque) or indexed
//! (PNG-8: a palette of up to 256 colours, 1–8 bits per pixel), adaptive row filters, the
//! resolution as a `pHYs` chunk and optional Adam7 interlacing (the image builds up progressively
//! while it loads). Foundation filters rows and compresses them into a single zlib stream.

use std::borrow::Cow;

use super::quantize::Indexed;

/// What goes into the file besides the pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PngOptions {
    /// Pixels per inch, stored as pixels per metre in `pHYs` (`None`: no `pHYs` chunk).
    pub ppi: Option<f64>,
    /// Adam7 interlacing.
    pub interlaced: bool,
}

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
/// Most image data bytes per `IDAT` chunk.
const IDAT_MAX: usize = 1 << 20;
/// Adam7 passes: (x0, y0, dx, dy).
const ADAM7: [(u32, u32, u32, u32); 7] = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];

/// Pixels per metre for a resolution in pixels per inch (the unit `pHYs` stores).
pub fn pixels_per_metre(ppi: f64) -> u32 {
    pluma_doc::ppi::pixels_per_metre(ppi)
}

/// A whole `pHYs` chunk (length, type, data, CRC) declaring `x` × `y` pixels per inch.
pub fn phys_chunk(x: f64, y: f64) -> Vec<u8> {
    pluma_doc::ppi::phys_chunk(x, y)
}

/// Encode straight-alpha RGBA8 pixels (`width`×`height`, row-major) as a PNG file.
pub fn encode(rgba: &[u8], width: u32, height: u32, o: &PngOptions) -> Result<Vec<u8>, String> {
    check_size(width, height)?;
    if rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        return Err("PNG encoding failed: pixel buffer doesn't match the image size".into());
    }
    let px = rgba.as_chunks::<4>().0;
    let opaque = px.iter().all(|p| p[3] == 255);
    let (channels, color_type) = if opaque { (3, 2) } else { (4, 6) };
    write(rgba, width, height, Layout { channels, bits: 8, color_type }, &[], o)
}

/// Encode grey levels with alpha (two bytes a pixel, `width`×`height`, row-major) as a greyscale
/// PNG: grey and alpha (colour type 4), or grey alone (colour type 0) when every pixel is opaque.
pub fn encode_gray(gray_alpha: &[u8], width: u32, height: u32, o: &PngOptions) -> Result<Vec<u8>, String> {
    check_size(width, height)?;
    if gray_alpha.len() as u64 != u64::from(width) * u64::from(height) * 2 {
        return Err("PNG encoding failed: pixel buffer doesn't match the image size".into());
    }
    let px = gray_alpha.as_chunks::<2>().0;
    let (channels, color_type) = if px.iter().all(|p| p[1] == 255) { (1, 0) } else { (2, 4) };
    write(gray_alpha, width, height, Layout { channels, bits: 8, color_type }, &[], o)
}

/// Encode a palette image as an indexed PNG (colour type 3: `PLTE`, and `tRNS` for its
/// transparent entry) at 1, 2, 4 or 8 bits per pixel, as few as the palette needs.
pub fn encode_indexed(img: &Indexed, o: &PngOptions) -> Result<Vec<u8>, String> {
    check_size(img.width, img.height)?;
    if img.indices.len() as u64 != u64::from(img.width) * u64::from(img.height) || img.palette.is_empty() || img.palette.len() > 256 {
        return Err("PNG encoding failed: the palette image is malformed".into());
    }
    let bits = match img.palette.len() {
        0..=2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    };
    let plte = img.palette.concat();
    // Alpha of the entries up to the transparent one (the rest are opaque).
    let trns: Vec<u8> = img.transparent.map(|t| (0..=t).map(|i| if i == t { 0 } else { 255 }).collect()).unwrap_or_default();
    let mut extra: Vec<(&[u8; 4], &[u8])> = vec![(b"PLTE", &plte)];
    if !trns.is_empty() {
        extra.push((b"tRNS", &trns));
    }
    write(&img.indices, img.width, img.height, Layout { channels: 1, bits, color_type: 3 }, &extra, o)
}

fn check_size(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
        return Err(format!("PNG encoding failed: {width} × {height} pixels is not a valid image size"));
    }
    Ok(())
}

/// How pixels are stored: bytes per pixel (one per index for palette images), bits per sample
/// in the file and the PNG colour type.
#[derive(Clone, Copy)]
struct Layout {
    channels: usize,
    bits: u8,
    color_type: u8,
}

/// Write the file: signature, `IHDR`, `pHYs`, the `extra` chunks, the filtered and compressed
/// pixels (including any source alpha, packed to the output layout) and `IEND`.
fn write(pixels: &[u8], width: u32, height: u32, layout: Layout, extra: &[(&[u8; 4], &[u8])], o: &PngOptions) -> Result<Vec<u8>, String> {
    let Layout { channels, bits, color_type } = layout;
    let mut out = Vec::with_capacity((pixels.len() / 2).min(IDAT_MAX) + 64);
    out.extend_from_slice(SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    // Bit depth, colour type, deflate compression, adaptive filtering, interlace method.
    ihdr.extend_from_slice(&[bits, color_type, 0, 0, u8::from(o.interlaced)]);
    chunk(&mut out, b"IHDR", &ihdr);
    if let Some(ppi) = o.ppi {
        out.extend_from_slice(&phys_chunk(ppi, ppi));
    }
    for (ty, data) in extra {
        chunk(&mut out, ty, data);
    }
    let mut encoder = nodalia_zlib::Encoder::new(6);
    let mut data = Vec::new();
    let mut emit = |filter, line: &[u8]| {
        encoder.push(&mut data, &[filter]);
        encoder.push(&mut data, line);
        if data.len() >= IDAT_MAX {
            for part in data.chunks(IDAT_MAX) {
                chunk(&mut out, b"IDAT", part);
            }
            data.clear();
        }
    };
    // Opaque inputs retain their original alpha until each row is produced.
    let source = channels + usize::from(matches!(color_type, 0 | 2));
    let result = if !o.interlaced && bits == 8 && source == channels {
        nodalia_raster::filters::filter_rows(pixels, width as usize * channels, channels, &mut emit)
    } else {
        let passes = if o.interlaced { &ADAM7[..] } else { &[(0, 0, 1, 1)][..] };
        passes.iter().try_for_each(|&(x0, y0, dx, dy)| {
            let w = width.saturating_sub(x0).div_ceil(dx) as usize;
            let h = height.saturating_sub(y0).div_ceil(dy) as usize;
            if w == 0 || h == 0 {
                return Ok(());
            }
            let stride = (w * channels).div_ceil(8 / bits as usize);
            let input_stride = width as usize * source;
            let fill = |i: usize, dest: &mut [u8]| {
                let y = y0 as usize + i * dy as usize;
                let row = &pixels[y * input_stride..][..input_stride];
                let samples = row.chunks_exact(source).skip(x0 as usize).step_by(dx as usize);
                if bits == 8 {
                    for (dst, sample) in dest.chunks_exact_mut(channels).zip(samples) {
                        dst.copy_from_slice(&sample[..channels]);
                    }
                } else {
                    // Palette indices occupy the most significant bits first. Padding starts at zero.
                    let per = 8 / bits as usize;
                    for (x, sample) in samples.enumerate() {
                        dest[x / per] |= (sample[0] & ((1 << bits) - 1)) << (8 - bits as usize * (x % per + 1));
                    }
                }
            };
            nodalia_raster::filters::filter_generated_rows(h, stride, channels, fill, &mut emit)
        })
    };
    result.map_err(|error| format!("PNG row filtering failed: {error:?}"))?;
    encoder.finish(&mut data);
    for part in data.chunks(IDAT_MAX) {
        chunk(&mut out, b"IDAT", part);
    }
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

/// The signature and the IHDR chunk (length, type, 13 data bytes, CRC), which comes first.
const HEADER: usize = 8 + 12 + 13;

/// `png` (a PNG file) with a text chunk per `(keyword, text)` right after its header: `tEXt`, or
/// uncompressed `iTXt` (UTF-8) for text beyond Latin-1. Keywords are 1–79 printable ASCII
/// characters (others are skipped). Unchanged when it doesn't start with a PNG header.
pub fn with_text(png: Vec<u8>, entries: &[(&str, Cow<str>)]) -> Vec<u8> {
    let chunks: Vec<([u8; 4], Vec<u8>)> = entries
        .iter()
        .filter(|(keyword, _)| !keyword.is_empty() && keyword.len() <= 79 && keyword.bytes().all(|b| (32..=126).contains(&b)))
        .map(|(keyword, text)| {
            let mut data = keyword.as_bytes().to_vec();
            data.push(0);
            let latin1: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect();
            match latin1 {
                Some(bytes) => {
                    data.extend(bytes);
                    (*b"tEXt", data)
                }
                None => {
                    // Uncompressed, no language tag, no translated keyword.
                    data.extend_from_slice(&[0, 0, 0, 0]);
                    data.extend_from_slice(text.as_bytes());
                    (*b"iTXt", data)
                }
            }
        })
        .collect();
    with_chunks(png, &chunks)
}

/// `png` marked as sRGB (an `sRGB` chunk, perceptual intent) right after its header, so browsers
/// show its colours as they are. Unchanged when it doesn't start with a PNG header.
pub fn with_srgb(png: Vec<u8>) -> Vec<u8> {
    with_chunks(png, &[(*b"sRGB", vec![0])])
}

/// `png` with `chunks` (type, data) right after its header; chunks too large for a PNG are
/// skipped. Unchanged when there are none or it doesn't start with a PNG header.
fn with_chunks(png: Vec<u8>, chunks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    if chunks.is_empty() || !png.starts_with(SIGNATURE) || png.get(12..16) != Some(b"IHDR".as_slice()) || png.len() < HEADER {
        return png;
    }
    let mut out = Vec::with_capacity(png.len() + chunks.iter().map(|(_, d)| d.len() + 12).sum::<usize>());
    out.extend_from_slice(&png[..HEADER]);
    for (ty, data) in chunks {
        if u32::try_from(data.len()).is_ok() {
            chunk(&mut out, ty, data);
        }
    }
    out.extend_from_slice(&png[HEADER..]);
    out
}

/// Rows of one-byte pixels packed `bits` per pixel, most significant first (each row starts on a
/// byte); at 8 bits the pixels as they are.
pub(super) fn pack(px: &[u8], w: u32, h: u32, bits: u8) -> Cow<'_, [u8]> {
    if bits >= 8 {
        return Cow::Borrowed(px);
    }
    let per = (8 / bits) as usize;
    let mut out = Vec::with_capacity(h as usize * (w as usize).div_ceil(per));
    for row in px.chunks(w.max(1) as usize) {
        for group in row.chunks(per) {
            let byte = group.iter().enumerate().fold(0u8, |b, (i, v)| b | (v & ((1 << bits) - 1)) << (8 - bits as usize * (i + 1)));
            out.push(byte);
        }
    }
    Cow::Owned(out)
}

/// Append one chunk: length, type, data, CRC of type and data.
fn chunk(out: &mut Vec<u8>, ty: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(ty);
    out.extend_from_slice(data);
    let crc = nodalia_inflate::extend_crc32(nodalia_inflate::crc32(ty), data);
    out.extend_from_slice(&crc.to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omitted_alpha_and_packed_passes_keep_odd_width_samples() {
        let (width, height) = (17, 15);
        for interlaced in [false, true] {
            let options = PngOptions { ppi: None, interlaced };
            let rgba: Vec<_> = (0..width * height).flat_map(|i| [i as u8, 41, 99, 255]).collect();
            let png = encode(&rgba, width, height, &options).unwrap();
            assert_eq!(png[25], 2);
            let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
            assert_eq!(decoded.to_rgba8().as_raw(), &rgba);
            let indices: Vec<_> = (0..width * height).map(|i| (i % 4) as u8).collect();
            let palette = vec![[0, 0, 0], [1, 1, 1], [2, 2, 2], [3, 3, 3]];
            let img = Indexed { width, height, palette, transparent: None, indices };
            let png = encode_indexed(&img, &options).unwrap();
            assert_eq!(png[24], 2);
            let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
            assert_eq!(decoded.to_luma8().as_raw(), &img.indices);
        }
    }

    #[test]
    fn narrow_gray_alpha_passes_preserve_every_sample() {
        for width in [1, 2, 7, 9] {
            let pixels: Vec<u8> = (0..width * 11).flat_map(|x| [x as u8, (255 - x) as u8]).collect();
            for interlaced in [false, true] {
                let png = encode_gray(&pixels, width, 11, &PngOptions { ppi: None, interlaced }).unwrap();
                let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
                assert_eq!(decoded.to_luma_alpha8().as_raw(), &pixels);
            }
        }
    }

    #[test]
    fn one_stream_spans_multiple_idat_chunks_with_and_without_interlacing() {
        let mut state = 0xabcdef01u32;
        let mut pixels = vec![0u8; 640 * 480 * 4];
        for byte in &mut pixels {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *byte = state as u8;
        }
        for interlaced in [false, true] {
            let options = PngOptions { ppi: None, interlaced };
            let png = encode(&pixels, 640, 480, &options).unwrap();
            let mut at = SIGNATURE.len();
            let mut count = 0;
            while at < png.len() {
                let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
                let end = at + 8 + len;
                let mut crc = flate2::Crc::new();
                crc.update(&png[at + 4..end]);
                assert_eq!(&png[end..end + 4], &crc.sum().to_be_bytes());
                if &png[at + 4..at + 8] == b"IDAT" {
                    assert!(len <= IDAT_MAX);
                    count += 1;
                }
                at = end + 4;
            }
            assert!(count > 1);
            let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
            assert_eq!(image.to_rgba8().as_raw(), &pixels);
        }
    }
}
