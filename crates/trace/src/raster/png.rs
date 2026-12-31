//! Trace in stored coordinates. Profiles and EXIF are deliberately not
//! applied here, matching the renderer and the trace placement transform.
use super::{BoxFilter, Raster, TraceError, fit_size, span};
use nodalia_image_codecs::{Limits, RasterColorType, RasterInspection};
use nodalia_raster::{
    encode::Layout,
    png::decode::{Decoder, Error, Rows, prefix},
};

fn bad(error: Error) -> TraceError {
    TraceError::Decode(format!("invalid PNG for tracing ({error:?})"))
}

pub(super) fn inspection(bytes: &[u8], limits: &Limits) -> Result<Option<RasterInspection>, TraceError> {
    let Ok(info) = prefix(bytes) else { return Ok(None) };
    let h = info.header;
    let pixels = u64::from(h.width) * u64::from(h.height);
    if h.width > limits.max_width
        || h.height > limits.max_height
        || pixels > limits.max_pixels
        || pixels.saturating_mul(h.bytes_per_pixel()) > limits.max_alloc
    {
        return Err(TraceError::TooLarge { width: h.width, height: h.height, max: limits.max_pixels >> 20 });
    }
    let stored = pixels.saturating_mul(u64::from(info.stored_bits)).div_ceil(8);
    if stored > (bytes.len() as u64).saturating_mul(1100).saturating_add(1 << 20) {
        return Err(bad(Error::Invalid));
    }
    let (channels, color_type) = match h.layout {
        Layout::Gray => (1, RasterColorType::Gray),
        Layout::GrayAlpha => (2, RasterColorType::GrayAlpha),
        Layout::Rgb => (3, RasterColorType::Rgb),
        Layout::Rgba => (4, RasterColorType::Rgba),
    };
    Ok(Some(RasterInspection {
        width: h.width,
        height: h.height,
        channels,
        bits_per_sample: if h.deep { 16 } else { 8 },
        color_type,
        palette: None,
        transparent_index: None,
    }))
}

pub(super) fn read(bytes: &[u8], max_pixels: u64, max_alloc: u64, target: u64) -> Result<Option<Raster>, TraceError> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(None);
    }
    let Ok(info) = prefix(bytes) else { return Ok(None) };
    let (w, h) = (info.header.width, info.header.height);
    if u64::from(w) * u64::from(h) <= target || info.header.interlaced {
        let reader = match Decoder::new(bytes, max_pixels, max_alloc) {
            Ok(reader) => reader,
            Err(Error::Unsupported) => return Ok(None),
            Err(e) => return Err(bad(e)),
        };
        let raster = Raster::new(w, h, reader.rgba8(max_alloc).map_err(bad)?)?;
        return Ok(Some(if u64::from(w) * u64::from(h) > target { Raster::fitted(&raster, target) } else { raster }));
    }
    let mut rows = match Rows::progressive(bytes, max_pixels, max_alloc) {
        Ok(rows) => rows,
        Err(Error::Unsupported) => return Ok(None),
        Err(e) => return Err(bad(e)),
    };
    let (nw, nh) = fit_size(w, h, target);
    let mut filter = BoxFilter::new(w, nw, nh);
    let mut line = vec![0; w as usize * 4];
    for y in 0..nh {
        let src = span(y, nh, h);
        for _ in src.clone() {
            if !rows.read_rgba8(&mut line).map_err(bad)? {
                return Err(bad(Error::Invalid));
            }
            if src.len() == 1 {
                filter.single(&line);
            } else {
                filter.add(&line);
            }
        }
        if src.len() > 1 {
            filter.emit(src.len());
        }
    }
    Raster::new(nw, nh, filter.out).map(Some)
}

// Keep just the mask and one converted line, including for 16-bit alpha
// and transparency keys. Interlacing needs the compatibility reader here.
pub(crate) fn alpha(bytes: &[u8], max_pixels: u64, max_alloc: u64) -> Result<Option<(u32, u32, Vec<u8>)>, TraceError> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(None);
    }
    let mut rows = match Rows::progressive(bytes, max_pixels, max_alloc) {
        Ok(rows) => rows,
        Err(Error::Unsupported) => return Ok(None),
        Err(e) => return Err(bad(e)),
    };
    if !matches!(rows.layout(), Layout::GrayAlpha | Layout::Rgba) {
        return Ok(None);
    }
    let (w, h) = rows.dimensions();
    let mut mask = Vec::new();
    mask.try_reserve_exact(w as usize * h as usize).map_err(|_| bad(Error::Limit))?;
    let mut line = vec![0; w as usize * 4];
    while rows.read_rgba8(&mut line).map_err(bad)? {
        mask.extend(line.as_chunks::<4>().0.iter().map(|p| p[3]));
    }
    Ok(Some((w, h, mask)))
}

#[cfg(test)]
mod tests {
    use super::{Raster, alpha, read};
    use nodalia_raster::encode::{Color, Layout, samples16};

    #[test]
    fn streamed_reduction_matches_the_same_blocks_and_clear_colours() {
        let raster = Raster::from_fn(11, 7, |x, y| [x as u8 * 21, y as u8 * 31, 19, if x < 5 { 0 } else { (x * y) as u8 * 3 }]);
        let bytes = raster.encode_png();
        for target in [1, 2, 7, 17, 50, 76, 77] {
            let result = read(&bytes, 77, 308, target).unwrap().unwrap();
            assert_eq!(result, Raster::fitted(&raster, target));
        }
    }

    #[test]
    fn one_row_preserves_hidden_rgb_and_weights_neighbours() {
        let raster = Raster::new(4, 1, vec![101, 56, 89, 0, 9, 8, 7, 1, 255, 0, 0, 0, 4, 91, 9, 255]).unwrap();
        let reduced = read(&raster.encode_png(), 4, 16, 3).unwrap().unwrap();
        assert_eq!((reduced.width, reduced.height), (3, 1));
        assert_eq!(reduced.rgba, [101, 56, 89, 0, 9, 8, 7, 1, 4, 91, 9, 128]);
    }

    #[test]
    fn deep_alpha_rounds_samples_and_checks_the_final_idat() {
        let mut bytes = samples16(3, 1, Layout::GrayAlpha, &[1, 128, 1000, 129, 65535, 65535], Color::Untagged).unwrap();
        assert_eq!(alpha(&bytes, 3, 12).unwrap(), Some((3, 1, vec![0, 1, 255])));
        assert!(alpha(&bytes, 3, 11).is_err());
        let crc = bytes.len() - 13;
        bytes[crc] ^= 1;
        assert!(read(&bytes, 3, 12, 2).is_err());
        assert!(alpha(&bytes, 3, 12).is_err());
    }
}
