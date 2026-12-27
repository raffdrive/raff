//! Small changes to a picture: turned, mirrored, cut and smaller. A JPEG stays a JPEG, and so do PNG
//! and WebP. Everything else becomes a JPEG, because no browser could show it anyway.

use std::fs::File;
use std::io::{BufReader, Cursor, Write};

use exif::experimental::Writer;
use exif::{Exif, Reader, Tag, Value};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{PngDecoder, PngEncoder};
use image::codecs::webp::WebPDecoder;
use image::metadata::Orientation;
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader,
};
use img_parts::ImageEXIF;
use img_parts::webp::WebP;
use moxcms::{ColorProfile, DataColorSpace};
use serde::Deserialize;

use crate::Result;
use crate::pictures::{self, Picture};
use crate::read::{Kind, kind_of};

/// Nobody sees a difference, and a photo of a phone has about as many bytes as before.
const QUALITY: u8 = 92;
/// Of the longer side. The photos of phones have less than 13,000.
const MOST: u32 = 20_000;

/// In this order.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Edit {
    is_mirrored: bool,
    /// So many quarters to the right.
    turns: u8,
    crop: Option<Crop>,
    /// In pixels. Never wider than it was.
    width: Option<u32>,
}

/// What stays of the turned picture. All of it is from 0 to 1.
#[derive(Deserialize)]
struct Crop {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

/// What a picture knows about itself.
#[derive(Default)]
struct About {
    colours: Option<Vec<u8>>,
    /// When and where it was taken, and with what.
    exif: Option<Vec<u8>>,
}

pub fn edit(file: &File, how: &str, out: impl Write) -> Result<()> {
    let how: Edit = serde_json::from_str(how)?;
    let kind = kind_of(file)?;
    let (mut image, about, turned) = match kind {
        Kind::Photo(format) => photo(file, format)?,
        Kind::Heic => {
            let exif = Reader::new().read_from_container(&mut BufReader::new(file));
            let about = About { colours: None, exif: exif.ok().and_then(|exif| clean(&exif).ok()) };
            (pictures::heic(file, MOST)?.0, about, Orientation::NoTransforms)
        }
        _ => return Err("not a picture".into()),
    };
    image.apply_orientation(how.after(turned));
    if let Some(crop) = &how.crop {
        let (left, width) = part(image.width(), crop.left, crop.width);
        let (top, height) = part(image.height(), crop.top, crop.height);
        image = image.crop_imm(left, top, width, height);
    }
    if let Some(width) = how.width {
        let by = f64::from(width) / f64::from(image.width());
        image = Picture(image).scale(by)?.0;
    }
    match kind {
        Kind::Photo(ImageFormat::Png) => write(PngEncoder::new(out), &image, about),
        Kind::Photo(ImageFormat::WebP) => webp(image, about, out),
        _ => {
            let image = if matches!(image, DynamicImage::ImageLuma8(_)) {
                image
            } else {
                image.into_rgb8().into()
            };
            write(JpegEncoder::new_with_quality(out, QUALITY), &image, about)
        }
    }
}

impl Edit {
    /// How it was held comes first, then this. Both together are one step.
    const fn after(&self, turned: Orientation) -> Orientation {
        // Mirrored first, and then so many quarters to the right.
        let (was_mirrored, turns) = match turned {
            Orientation::NoTransforms => (false, 0),
            Orientation::Rotate90 => (false, 1),
            Orientation::Rotate180 => (false, 2),
            Orientation::Rotate270 => (false, 3),
            Orientation::FlipHorizontal => (true, 0),
            Orientation::Rotate270FlipH => (true, 1),
            Orientation::FlipVertical => (true, 2),
            Orientation::Rotate90FlipH => (true, 3),
        };
        // In a mirror, right is left.
        let turns = if self.is_mirrored { 4 - turns } else { turns } + self.turns % 4;
        match (self.is_mirrored != was_mirrored, turns % 4) {
            (false, 0) => Orientation::NoTransforms,
            (false, 1) => Orientation::Rotate90,
            (false, 2) => Orientation::Rotate180,
            (false, _) => Orientation::Rotate270,
            (true, 0) => Orientation::FlipHorizontal,
            (true, 1) => Orientation::Rotate270FlipH,
            (true, 2) => Orientation::FlipVertical,
            (true, _) => Orientation::Rotate90FlipH,
        }
    }
}

/// Where it begins, and how many pixels it has. At least one.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to `pixels`")]
fn part(pixels: u32, from: f64, length: f64) -> (u32, u32) {
    let at = |part: f64| (part.clamp(0.0, 1.0) * f64::from(pixels)).round() as u32;
    let from_pixel = at(from).min(pixels.saturating_sub(1));
    (from_pixel, at(length).clamp(1, pixels - from_pixel))
}

fn photo(file: &File, format: ImageFormat) -> Result<(DynamicImage, About, Orientation)> {
    let moves = match format {
        ImageFormat::Gif => true,
        ImageFormat::Png => PngDecoder::new(BufReader::new(file))?.is_apng()?,
        ImageFormat::WebP => WebPDecoder::new(BufReader::new(file))?.has_animation(),
        _ => false,
    };
    if moves {
        return Err("it moves".into());
    }
    let mut decoder = ImageReader::with_format(BufReader::new(pictures::again(file)?), format);
    decoder.no_limits(); // this whole program has one
    let mut decoder = decoder.into_decoder()?;
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let about = About {
        colours: decoder.icc_profile().unwrap_or_default(),
        exif: decoder
            .exif_metadata()
            .unwrap_or_default()
            .and_then(|exif| clean(&Reader::new().read_raw(exif).ok()?).ok()),
    };
    Ok((DynamicImage::from_decoder(decoder)?, about, turned))
}

/// Without how it was held, because it is turned already. And without the small picture that cameras
/// put in here: it would still show what somebody cut off.
fn clean(exif: &Exif) -> Result<Vec<u8>> {
    const OLD: [Tag; 6] = [
        Tag::Orientation,
        Tag::ImageWidth,
        Tag::ImageLength,
        Tag::PixelXDimension,
        Tag::PixelYDimension,
        Tag::MakerNote, // of the camera, and it can have a picture too
    ];
    let mut new = Writer::new();
    let is_kept = |field: &&exif::Field| {
        field.ifd_num == exif::In::PRIMARY
            && !OLD.contains(&field.tag)
            && !matches!(field.value, Value::Unknown(..))
    };
    exif.fields().filter(is_kept).for_each(|field| new.push_field(field));
    let mut bytes = Cursor::new(Vec::new());
    new.write(&mut bytes, exif.little_endian())?;
    Ok(bytes.into_inner())
}

fn write(mut to: impl ImageEncoder, image: &DynamicImage, about: About) -> Result<()> {
    // Those of a printer are of no use for a picture that is one for a screen now.
    let is_grey = !image.color().has_color();
    let fits = |colours: &Vec<u8>| {
        let space = ColorProfile::new_from_slice(colours).map(|colours| colours.color_space);
        space.is_ok_and(|space| {
            space == if is_grey { DataColorSpace::Gray } else { DataColorSpace::Rgb }
        })
    };
    if let Some(colours) = about.colours.filter(fits) {
        to.set_icc_profile(colours)?;
    }
    if let Some(exif) = about.exif {
        to.set_exif_metadata(exif)?;
    }
    let color = ExtendedColorType::from(image.color());
    Ok(to.write_image(image.as_bytes(), image.width(), image.height(), color)?)
}

fn webp(image: DynamicImage, about: About, out: impl Write) -> Result<()> {
    let image = Picture(image).usual_colours(about.colours.as_deref());
    let mut webp = WebP::from_bytes(image.webp(f32::from(QUALITY))?.into())?;
    webp.set_exif(about.exif.map(Into::into));
    Ok(webp.encoder().write_to(out).map(drop)?)
}
