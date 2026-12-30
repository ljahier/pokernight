// Pixel-level operations tiny-skia does not offer: blur, conic gradients,
// colour filters, texture decoding and the hand-over to iced.

use iced::widget::image::Handle;
use tiny_skia::{
    Color,
    ColorU8,
    Pixmap,
    PremultipliedColorU8,
};

// Turns a premultiplied pixmap into the straight RGBA image iced expects.
pub fn handle(pixmap: &Pixmap) -> Handle {
    let rgba: Vec<u8> = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    Handle::from_rgba(pixmap.width(), pixmap.height(), rgba)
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
// deviation. Pixels beyond the edges count as transparent.
pub fn blur(
    pixmap: &mut Pixmap,
    radius: u16,
) {
    let radius = usize::from(radius);
    if radius == 0 {
        return;
    }
    let Ok(width) = usize::try_from(pixmap.width()) else {
        return;
    };
    let rows: Vec<Vec<[f32; 4]>> = pixmap
        .pixels()
        .chunks_exact(width)
        .map(|row| row.iter().map(|pixel| channels(*pixel)).collect())
        .collect();
    let rows = (0..3).fold(rows, |rows, _| {
        let rows: Vec<_> = rows.iter().map(|row| blur_line(row, radius)).collect();
        let columns: Vec<_> = transpose(&rows)
            .iter()
            .map(|column| blur_line(column, radius))
            .collect();
        transpose(&columns)
    });
    for (target, value) in pixmap.pixels_mut().iter_mut().zip(rows.iter().flatten()) {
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

fn blur_line(
    line: &[[f32; 4]],
    radius: usize,
) -> Vec<[f32; 4]> {
    let window = float(radius.saturating_mul(2).saturating_add(1));
    // prefix[i] is the sum of the first i pixels.
    let prefix: Vec<[f32; 4]> = std::iter::once([0.0; 4])
        .chain(line.iter().scan([0.0_f32; 4], |sum, pixel| {
            *sum = add(*sum, *pixel);
            Some(*sum)
        }))
        .collect();
    let at = |index: usize| {
        prefix
            .get(index.min(line.len()))
            .copied()
            .unwrap_or([0.0; 4])
    };
    (0..line.len())
        .map(|index| {
            let high = at(index.saturating_add(radius).saturating_add(1));
            let low = at(index.saturating_sub(radius));
            add(high, low.map(|value| -value)).map(|value| value / window)
        })
        .collect()
}

fn add(
    left: [f32; 4],
    right: [f32; 4],
) -> [f32; 4] {
    let [a, b, c, d] = left;
    let [e, f, g, h] = right;
    [a + e, b + f, c + g, d + h]
}

fn transpose(rows: &[Vec<[f32; 4]>]) -> Vec<Vec<[f32; 4]>> {
    let width = rows.first().map_or(0, Vec::len);
    (0..width)
        .map(|column| {
            rows.iter()
                .filter_map(|row| row.get(column).copied())
                .collect()
        })
        .collect()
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
