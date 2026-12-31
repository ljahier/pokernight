// Writes the application icon in the sizes the app bundles take, named as
// macOS icon sets name them, into a folder:
//
//     cargo run --release --example icon -- target/icon
//
// The tile is painted at 1152 pixels with a margin, then brought down to
// each size: at 1024 it covers 825 pixels, as the macOS icon grid asks.

use std::error::Error;
use std::path::PathBuf;

use image::RgbaImage;
use image::imageops::{
    self,
    FilterType,
};

// 128 units at four times the window icon's size, 512 units, and 32 units of
// margin each side: 576 units, 1152 pixels.
const ZOOM: u16 = 4;
const PADDING: u16 = 32;
const SIZES: [(u32, &str); 5] = [
    (32, "icon_32x32.png"),
    (128, "icon_128x128.png"),
    (256, "icon_256x256.png"),
    (512, "icon_512x512.png"),
    (1024, "icon_512x512@2x.png"),
];

fn main() -> Result<(), Box<dyn Error>> {
    let folder = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("target/icon"), PathBuf::from);
    let (rgba, width, height) = poker::paint::icon_at(ZOOM, PADDING)?;
    let painted = RgbaImage::from_raw(width, height, rgba).ok_or("the icon has the wrong size")?;
    std::fs::create_dir_all(&folder)?;
    for (side, name) in SIZES {
        imageops::resize(&painted, side, side, FilterType::Lanczos3).save(folder.join(name))?;
    }
    Ok(())
}
