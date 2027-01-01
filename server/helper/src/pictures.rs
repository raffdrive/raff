//! Small pictures of photos, films, PDFs and album covers.

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::sync::Arc;

use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Page;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage, RgbaImage};
use jpeg_decoder::PixelFormat;
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use rustix::process::{Resource, Rlimit, Signal, setrlimit};

use crate::Result;
use crate::film::usual_colours;

/// The longer side, in pixels. Enough for a tile on a phone with a very sharp screen.
const SMALL: u32 = 512;
/// Enough to fill a big screen. A photo of 5 MB has 300 KB then.
pub const LARGE: u32 = 2048;
const QUALITY: f32 = 78.0;

pub struct Picture(pub DynamicImage);

/// Nothing came out of ffmpeg: the file is damaged, or ffmpeg had not enough memory.
#[derive(Debug)]
pub struct NoPicture;

impl Error for NoPicture {}

impl Display for NoPicture {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        to.write_str("no picture")
    }
}

impl Picture {
    /// Not wider and not higher than this.
    fn shrink(self, most: u32) -> Result<Self> {
        let longer = self.0.width().max(self.0.height());
        self.scale(f64::from(most) / f64::from(longer))
    }

    /// Never bigger than it was.
    pub fn scale(self, by: f64) -> Result<Self> {
        let Self(image) = self;
        if by >= 1.0 {
            return Ok(Self(image));
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to `side`")]
        let side = |side: u32| (f64::from(side) * by).round().max(1.0) as u32;
        let mut smaller =
            DynamicImage::new(side(image.width()), side(image.height()), image.color());
        let how = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::CatmullRom));
        Resizer::new().resize(&image, &mut smaller, &how)?;
        Ok(Self(smaller))
    }

    /// Every phone has colours of its own, but a small picture is for all screens. Whatever is
    /// strange about them: a photo with slightly wrong colours is better than none.
    pub fn usual_colours(self, of_file: Option<&[u8]>) -> Self {
        let Self(image) = self;
        let has_holes = image.color().has_alpha();
        let layout = if has_holes { Layout::Rgba } else { Layout::Rgb };
        let mut image: DynamicImage =
            if has_holes { image.into_rgba8().into() } else { image.into_rgb8().into() };
        let to = ColorProfile::new_srgb();
        let change = of_file
            .and_then(|from| ColorProfile::new_from_slice(from).ok())
            .filter(|from| from.color_space == DataColorSpace::Rgb)
            .and_then(|from| {
                from.create_transform_8bit(layout, &to, layout, TransformOptions::default()).ok()
            });
        if let Some(change) = change {
            let mut pixels = image.as_bytes().to_vec();
            if change.transform(image.as_bytes(), &mut pixels).is_ok() {
                let (width, height) = (image.width(), image.height());
                let changed = if has_holes {
                    RgbaImage::from_raw(width, height, pixels).map(DynamicImage::from)
                } else {
                    RgbImage::from_raw(width, height, pixels).map(DynamicImage::from)
                };
                image = changed.unwrap_or(image);
            }
        }
        Self(image)
    }

    pub fn webp(&self, quality: f32) -> Result<Vec<u8>> {
        let Self(image) = self;
        let (pixels, width, height) = (image.as_bytes(), image.width(), image.height());
        let encoder = if image.color().has_alpha() {
            webp::Encoder::from_rgba(pixels, width, height)
        } else {
            webp::Encoder::from_rgb(pixels, width, height)
        };
        let webp = encoder.encode_simple(false, quality).map_err(|e| format!("no WebP: {e:?}"))?;
        Ok(webp.to_vec())
    }

    /// The large one first, then the small one out of it.
    pub fn both(self) -> Result<(Vec<u8>, Vec<u8>)> {
        let large = self.webp(QUALITY)?;
        Ok((large, self.small()?))
    }

    pub fn small(self) -> Result<Vec<u8>> {
        self.shrink(SMALL)?.webp(QUALITY)
    }
}

/// What Rust reads by itself.
pub fn photo(file: &File, format: ImageFormat) -> Result<Picture> {
    let mut decoder = ImageReader::with_format(BufReader::new(file), format).into_decoder()?;
    let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let colours = decoder.icc_profile().unwrap_or_default();
    let (width, height) = decoder.dimensions();
    let is_big = format == ImageFormat::Jpeg && width.max(height) > 2 * LARGE;
    let image = match is_big.then(|| big_jpeg(file)) {
        Some(Ok(image)) => image,
        _ => DynamicImage::from_decoder(decoder)?,
    };
    let mut picture = Picture(image).shrink(LARGE)?.usual_colours(colours.as_deref());
    picture.0.apply_orientation(turn); // the phone was held like this
    Ok(picture)
}

/// Reads it at a half, a quarter or an eighth of its size. 50 megapixels need 40 MB this way,
/// and not 200.
fn big_jpeg(file: &File) -> Result<DynamicImage> {
    let mut decoder = jpeg_decoder::Decoder::new(BufReader::new(again(file)?));
    let most = u16::try_from(LARGE)?;
    decoder.scale(most, most)?;
    let pixels = decoder.decode()?;
    let info = decoder.info().ok_or("no size")?;
    if info.pixel_format != PixelFormat::RGB24 {
        return Err("for a printer, not for a screen".into());
    }
    let image = RgbImage::from_raw(info.width.into(), info.height.into(), pixels);
    Ok(image.ok_or("too short")?.into())
}

/// From its beginning.
pub fn again<F: Seek>(mut file: F) -> Result<F> {
    file.rewind()?;
    Ok(file)
}

/// What needs ffmpeg: photos of iPhones. Not wider and not higher than this.
pub fn heic(file: &File, most: u32) -> Result<Picture> {
    let picture = ffmpeg(file, &[], most, "null")?;
    let mut start = Vec::new();
    again(file)?.take(64 * 1024).read_to_end(&mut start)?;
    // Its colours are in a box that begins with these letters, and before them its length.
    let colours = start.windows(8).position(|bytes| bytes == b"colrprof").and_then(|at| {
        let length = start.get(at.checked_sub(4)?..at)?.try_into().ok()?;
        start.get(at + 8..(at - 4).checked_add(u32::from_be_bytes(length) as usize)?)
    });
    Ok(picture.usual_colours(colours))
}

/// A moment of the film. The very first one is often black. A song has only its cover, at no time.
pub fn film(file: &File) -> Result<Picture> {
    let colours = usual_colours(file).unwrap_or("null".into());
    for moment in ["10", "1"] {
        match ffmpeg(file, &["-ss", moment], LARGE, &colours) {
            Err(error) if error.is::<NoPicture>() => {} // it is shorter
            done => return done,
        }
    }
    ffmpeg(file, &[], LARGE, &colours)
}

fn ffmpeg(file: &File, moment: &[&str], most: u32, colours: &str) -> Result<Picture> {
    // An iPhone photo is 48 small ones, each with threads of its own. Together their stacks would
    // be more than all the memory we have.
    let stack = Rlimit { current: Some(1024 * 1024), maximum: Some(1024 * 1024) };
    setrlimit(Resource::Stack, stack)?;
    // The pictures of a DVD are stored narrower than they are shown.
    let change = format!(
        "scale='min({most},iw*sar)':'min({most},ih)':force_original_aspect_ratio=decrease:\
         flags=area:reset_sar=1,{colours}"
    );
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error"])
        // More threads need more memory, and this work is never in a hurry.
        .args(["-threads", "1", "-filter_threads", "1", "-filter_complex_threads", "1"])
        .args(moment)
        .args(["-fd", "0", "-i", "fd:", "-filter_complex", &change])
        .args(["-frames:v", "1", "-c:v", "ppm", "-f", "image2pipe", "pipe:1"])
        .stdin(again(file)?.try_clone()?)
        .stdout(Stdio::piped())
        .spawn()?;
    let mut image = Vec::new();
    if let Some(out) = &mut ffmpeg.stdout {
        out.read_to_end(&mut image)?;
    }
    let status = ffmpeg.wait()?;
    if status.signal() == Some(Signal::XCPU.as_raw()) {
        return Err("too long".into());
    }
    if image.is_empty() {
        return Err(NoPicture.into());
    }
    Ok(Picture(image::load_from_memory_with_format(&image, ImageFormat::Pnm)?.into_rgb8().into()))
}

/// The first page.
pub fn page(pdf: &Arc<Vec<u8>>) -> Result<Picture> {
    let pdf = Pdf::new(Arc::clone(pdf)).map_err(|e| format!("{e:?}"))?;
    draw(pdf.pages().first().ok_or("no pages")?, SMALL)
}

/// One page, so many pixels on its longer side.
pub fn draw(page: &Page<'_>, side: u32) -> Result<Picture> {
    let (width, height) = page.render_dimensions();
    #[allow(clippy::cast_precision_loss, reason = "it is a small number")]
    let by = side as f32 / width.max(height).max(1.0);
    let size = PixmapSettings { x_scale: by, y_scale: by, bg_color: WHITE };
    let (cache, settings) = (RenderCache::new(), InterpreterSettings::default());
    let page = hayro::render(page, &cache, &settings, &RenderSettings::default(), &size);
    let (width, height) = (page.width().into(), page.height().into());
    let image = RgbaImage::from_raw(width, height, page.data_as_u8_slice().to_vec());
    Ok(Picture(DynamicImage::from(image.ok_or("too short")?).into_rgb8().into()))
}
