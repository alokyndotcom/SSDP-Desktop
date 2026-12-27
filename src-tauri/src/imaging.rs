use std::io::Cursor;

use base64::Engine;

pub const PNG_UPLOAD_TARGET_BYTES: usize = 2 * 1024 * 1024;

pub fn encode_webp(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    const TARGET_BYTES: usize = 600 * 1024;
    let mut best: Option<Vec<u8>> = None;
    for quality in [82u8, 68, 55] {
        let mut out = Vec::new();
        let mut encoder = image_webp::WebPEncoder::new(&mut out);
        let mut params = image_webp::EncoderParams::default();
        params.use_lossy = true;
        params.lossy_quality = quality;
        encoder.set_params(params);
        encoder
            .encode(rgba, width, height, image_webp::ColorType::Rgba8)
            .map_err(|e| format!("WebP encode failed: {e}"))?;
        let fits = out.len() <= TARGET_BYTES;
        if best.as_ref().map_or(true, |b| out.len() < b.len()) {
            best = Some(out);
        }
        if fits {
            break;
        }
    }
    best.ok_or_else(|| "WebP encode produced no output".to_string())
}

pub fn encode_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::High);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG encode failed: {e}"))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| format!("PNG encode failed: {e}"))?;
    }
    Ok(out)
}

pub fn encode_online_image(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<(Vec<u8>, &'static str), String> {
    let png = encode_png(rgba, width, height)?;
    if png.len() <= PNG_UPLOAD_TARGET_BYTES {
        return Ok((png, "image/png"));
    }
    let webp = encode_webp(rgba, width, height)?;
    Ok((webp, "image/webp"))
}

pub fn webp_to_png(webp: &[u8]) -> Result<Vec<u8>, String> {
    let mut decoder =
        image_webp::WebPDecoder::new(Cursor::new(webp)).map_err(|e| format!("Invalid WebP image: {e}"))?;
    let (width, height) = decoder.dimensions();
    let has_alpha = decoder.has_alpha();
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| "Image is too large to save offline.".to_string())?;
    if size > 128 * 1024 * 1024 {
        return Err("Image is too large to save offline.".to_string());
    }
    let mut pixels = vec![0u8; size];
    decoder
        .read_image(&mut pixels)
        .map_err(|e| format!("Invalid WebP image: {e}"))?;
    if has_alpha {
        encode_png(&pixels, width, height)
    } else {
        let mut rgba = Vec::with_capacity(pixels.len() / 3 * 4);
        for rgb in pixels.chunks_exact(3) {
            rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        encode_png(&rgba, width, height)
    }
}

pub fn encode_base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}
