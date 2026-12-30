// Pixel-level operations tiny-skia does not offer: blur, conic gradients,
// colour filters, texture decoding and the hand-over to iced.

use iced::widget::image::Handle;
use image::codecs::png::{
    CompressionType,
    FilterType,
    PngEncoder,
};
use image::{
    ExtendedColorType,
    ImageEncoder,
};
use tiny_skia::{
    Color,
    ColorU8,
    Pixmap,
    PremultipliedColorU8,
};

// Turns a premultiplied pixmap into the image iced shows. The image is kept
// as a PNG: iced decodes it once to upload it to the GPU and drops the
// decoded pixels, so only the compressed copy stays in memory.
pub fn handle(pixmap: &Pixmap) -> Handle {
    let rgba = straight(pixmap);
    let (width, height) = (pixmap.width(), pixmap.height());
    let mut png = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive);
    match encoder.write_image(&rgba, width, height, ExtendedColorType::Rgba8) {
        Ok(()) => Handle::from_bytes(png),
        Err(error) => {
            tracing::warn!(message = "An image could not be compressed.", %error);
            Handle::from_rgba(width, height, rgba)
        }
    }
}

// The pixels as straight RGBA bytes, row by row.
pub fn straight(pixmap: &Pixmap) -> Vec<u8> {
    pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect()
}

pub fn decode_jpeg(bytes: &[u8]) -> Option<Pixmap> {
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
        .ok()?
        .to_rgba8();
    let mut pixmap = Pixmap::new(decoded.width(), decoded.height())?;
    for (target, source) in pixmap.pixels_mut().iter_mut().zip(decoded.pixels()) {
        let [red, green, blue, alpha] = source.0;
        *target = ColorU8::from_rgba(red, green, blue, alpha).premultiply();
    }
    Some(pixmap)
}

// Applies `filter` to every pixel's straight colour, channels from 0 to 1.
pub fn filter(
    pixmap: &mut Pixmap,
    filter: impl Fn([f32; 3]) -> [f32; 3],
) {
    for pixel in pixmap.pixels_mut() {
        let color = pixel.demultiply();
        let [red, green, blue] = filter([
            f32::from(color.red()) / 255.0,
            f32::from(color.green()) / 255.0,
            f32::from(color.blue()) / 255.0,
        ]);
        let alpha = f32::from(color.alpha()) / 255.0;
        *pixel = premultiplied([red, green, blue, alpha]);
    }
}

// A straight colour, channels from 0 to 1 and clamped, as a stored pixel.
fn premultiplied([red, green, blue, alpha]: [f32; 4]) -> PremultipliedColorU8 {
    let clamp = |value: f32| value.clamp(0.0, 1.0);
    Color::from_rgba(clamp(red), clamp(green), clamp(blue), clamp(alpha))
        .map_or(PremultipliedColorU8::TRANSPARENT, |color| {
            color.premultiply().to_color_u8()
        })
}

// Three box blurs of `radius` pixels, close to a gaussian of that standard
// deviation. Pixels beyond the edges count as transparent. The image is
// blurred in one buffer, line by line through two reused line buffers, so a
// large sprite does not scatter thousands of allocations.
pub fn blur(
    pixmap: &mut Pixmap,
    radius: u16,
) {
    let radius = usize::from(radius);
    let (Ok(width), Ok(height)) = (
        usize::try_from(pixmap.width()),
        usize::try_from(pixmap.height()),
    ) else {
        return;
    };
    if radius == 0 || width == 0 {
        return;
    }
    let mut values: Vec<[f32; 4]> = pixmap
        .pixels()
        .iter()
        .map(|pixel| channels(*pixel))
        .collect();
    let longest = width.max(height);
    let mut line = Vec::with_capacity(longest);
    let mut prefix = Vec::with_capacity(longest.saturating_add(1));
    for _ in 0..3 {
        for row in values.chunks_exact_mut(width) {
            line.clear();
            line.extend_from_slice(row);
            running_sums(&line, &mut prefix);
            for (target, value) in row.iter_mut().zip(blurred(&line, radius, &prefix)) {
                *target = value;
            }
        }
        for column in 0..width {
            line.clear();
            line.extend(values.iter().skip(column).step_by(width).copied());
            running_sums(&line, &mut prefix);
            let targets = values.iter_mut().skip(column).step_by(width);
            for (target, value) in targets.zip(blurred(&line, radius, &prefix)) {
                *target = value;
            }
        }
    }
    for (target, value) in pixmap.pixels_mut().iter_mut().zip(&values) {
        let [red, green, blue, alpha] = *value;
        // The sums are premultiplied: divide by alpha to store them straight.
        let straight = |channel: f32| if alpha > 0.0 { channel / alpha } else { 0.0 };
        *target = premultiplied([straight(red), straight(green), straight(blue), alpha]);
    }
}

fn channels(pixel: PremultipliedColorU8) -> [f32; 4] {
    [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
        .map(|channel| f32::from(channel) / 255.0)
}

// Fills `prefix` with the running sums of `line`: prefix[i] is the sum of
// the first i pixels.
fn running_sums(
    line: &[[f32; 4]],
    prefix: &mut Vec<[f32; 4]>,
) {
    prefix.clear();
    prefix.push([0.0; 4]);
    let mut sum = [0.0_f32; 4];
    for pixel in line {
        sum = add(sum, *pixel);
        prefix.push(sum);
    }
}

// The box average of every pixel of `line` from its running sums.
fn blurred(
    line: &[[f32; 4]],
    radius: usize,
    prefix: &[[f32; 4]],
) -> impl Iterator<Item = [f32; 4]> {
    let window = float(radius.saturating_mul(2).saturating_add(1));
    let length = line.len();
    let at = move |index: usize| prefix.get(index.min(length)).copied().unwrap_or([0.0; 4]);
    (0..length).map(move |index| {
        let high = at(index.saturating_add(radius).saturating_add(1));
        let low = at(index.saturating_sub(radius));
        add(high, low.map(|value| -value)).map(|value| value / window)
    })
}

fn add(
    left: [f32; 4],
    right: [f32; 4],
) -> [f32; 4] {
    let [a, b, c, d] = left;
    let [e, f, g, h] = right;
    [a + e, b + f, c + g, d + h]
}

fn float(value: usize) -> f32 { f32::from(u16::try_from(value).unwrap_or(u16::MAX)) }

// A conic gradient as CSS draws it: angles clockwise from the top, starting at
// `from_degrees`, stops as (share of the turn, colour).
pub fn conic(
    width: u32,
    height: u32,
    center: (f32, f32),
    from_degrees: f32,
    stops: &[(f32, Color)],
) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    let row_length = usize::try_from(width).ok()?;
    for (row, pixels) in pixmap.pixels_mut().chunks_exact_mut(row_length).enumerate() {
        let y = float(row) + 0.5 - center.1;
        for (column, pixel) in pixels.iter_mut().enumerate() {
            let x = float(column) + 0.5 - center.0;
            let degrees = x.atan2(-y).to_degrees() - from_degrees;
            let color = sample(stops, degrees.rem_euclid(360.0) / 360.0);
            *pixel = premultiplied([color.red(), color.green(), color.blue(), color.alpha()]);
        }
    }
    Some(pixmap)
}

fn sample(
    stops: &[(f32, Color)],
    share: f32,
) -> Color {
    let fallback = stops.first().map_or(Color::TRANSPARENT, |stop| stop.1);
    stops
        .windows(2)
        .find_map(|pair| match pair {
            [(start, from), (end, to)] if share <= *end => {
                let t = ((share - start) / (end - start).max(f32::EPSILON)).clamp(0.0, 1.0);
                let mix = |a: f32, b: f32| a + (b - a) * t;
                Color::from_rgba(
                    mix(from.red(), to.red()),
                    mix(from.green(), to.green()),
                    mix(from.blue(), to.blue()),
                    mix(from.alpha(), to.alpha()),
                )
            }
            _ => None,
        })
        .unwrap_or(fallback)
}
