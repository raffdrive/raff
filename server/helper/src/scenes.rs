//! What happens in a film, on one picture: 50 small ones, evenly spread from its beginning to its
//! end, in rows of ten. The player shows the right one over its time line.

use std::fs::File;
use std::io::Write;
use std::process::Command;

use image::{ImageFormat, RgbImage, imageops};
use rustix::process::{Resource, Rlimit, setrlimit};

use crate::Result;
use crate::film::{Film, usual_colours};
use crate::pictures::{NoPicture, Picture, again};

/// The website and the apps know these two numbers.
const SCENES: u32 = 50;
const ROW: u32 = 10;
/// The longer side of each. Sharp enough above a time line.
const SIDE: u32 = 240;
const QUALITY: f32 = 65.0;

pub fn scenes(file: &File, film: &Film, mut out: impl Write) -> Result<()> {
    let seconds = film.seconds.filter(|seconds| film.has_picture && *seconds >= 1.0);
    let seconds = seconds.ok_or(NoPicture)?;
    let stack = Rlimit { current: Some(1024 * 1024), maximum: Some(1024 * 1024) };
    setrlimit(Resource::Stack, stack)?;
    let colours = usual_colours(file).unwrap_or("null".into());
    let mut all: Option<RgbImage> = None;
    let mut last: Option<RgbImage> = None;
    for at in 0..SCENES {
        let moment = (f64::from(at) + 0.5) * seconds / f64::from(SCENES);
        // Where nothing can be seen, the one before still says more than a hole.
        let Some(scene) = scene(file, moment, &colours)?.or_else(|| last.take()) else { continue };
        let (width, height) = scene.dimensions();
        let all = all.get_or_insert_with(|| RgbImage::new(ROW * width, SCENES / ROW * height));
        let (left, top) = (at % ROW * width, at / ROW * height);
        imageops::replace(all, &scene, left.into(), top.into());
        last = Some(scene);
    }
    let all = all.ok_or(NoPicture)?;
    Ok(out.write_all(&Picture(all.into()).webp(QUALITY)?)?)
}

/// The nearest whole picture. The ones between only say what changed, so to have exactly this moment
/// would be seven times the work.
fn scene(file: &File, moment: f64, colours: &str) -> Result<Option<RgbImage>> {
    let filter = format!(
        "scale='min({SIDE},iw*sar)':'min({SIDE},ih)':force_original_aspect_ratio=decrease:\
         flags=area:reset_sar=1,{colours}"
    );
    let answer = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-threads", "1"])
        .args(["-filter_threads", "1", "-filter_complex_threads", "1"])
        .args([
            "-skip_frame",
            "nokey",
            "-noaccurate_seek",
            "-ss",
            &moment.to_string(),
            "-fd",
            "0",
            "-i",
            "fd:",
        ])
        .args(["-map", "0:V:0", "-vf", &filter, "-frames:v", "1"])
        .args(["-c:v", "ppm", "-f", "image2pipe", "pipe:1"])
        .stdin(again(file)?.try_clone()?)
        .output()?;
    let scene = image::load_from_memory_with_format(&answer.stdout, ImageFormat::Pnm);
    Ok(scene.ok().map(image::DynamicImage::into_rgb8))
}
