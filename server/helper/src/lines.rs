//! Finds the lines of writing in a picture, also if they are not straight, and cuts them out.

use std::path::Path;
use std::sync::Arc;

use image::RgbImage;
use image::imageops::{self, FilterType};
use rten::{Model, RunOptions, ThreadPool};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

use crate::Result;

/// So many pixels are enough to see where something is written: a page with 1280 on its longer side.
const ENOUGH: f32 = 1280.0 * 905.0;
/// The model takes only sides that can be divided by this.
const STEP: f32 = 32.0;
/// How sure it is that a point belongs to a line, and in the middle for the whole line.
const POINT: f32 = 0.2;
const LINE: f32 = 0.6;
/// The model marks only the heart of a line. The letters are bigger by about so much.
const GROW: f32 = 0.9;
/// The height of every line that we cut out, in pixels.
pub const HEIGHT: u32 = 48;
const WIDEST: f32 = 3200.0;

/// What the model learned with: the middle and the spread of blue, green and red.
const USUAL: [(f32, f32); 3] = [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)];

pub struct Finder(Model);

/// Where something is written, in pixels of the picture.
#[derive(Debug, Clone, Copy)]
pub struct Line {
    middle: (f32, f32),
    /// It goes there: the cosine and the sine.
    along: (f32, f32),
    pub length: f32,
    pub height: f32,
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "sides of pictures are small numbers"
)]
impl Finder {
    pub fn open(model: &Path) -> Result<Self> {
        Ok(Self(Model::load_file(model)?))
    }

    pub fn find(&self, picture: &RgbImage, threads: &Arc<ThreadPool>) -> Result<Vec<Line>> {
        let (width, height) = (picture.width() as f32, picture.height() as f32);
        let by = (ENOUGH / (width * height)).sqrt().min(1.0);
        let side = |side: f32| ((side * by / STEP).round().max(1.0) * STEP) as u32;
        let small = imageops::resize(picture, side(width), side(height), FilterType::Triangle);
        let mut given = Vec::with_capacity(small.len());
        for (colour, (middle, spread)) in [2, 1, 0].into_iter().zip(USUAL) {
            let of = small.as_raw().iter().skip(colour).step_by(3);
            given.extend(of.map(|it| (f32::from(*it) / 255.0 - middle) / spread));
        }
        let (across, down) = (small.width() as usize, small.height() as usize);
        let given = NdTensor::from_data([1, 3, down, across], given);
        let how = RunOptions::default().with_thread_pool(Some(Arc::clone(threads)));
        let sure = self.0.run_one(given.view().into(), Some(how))?;
        let sure: NdTensor<f32, 4> = sure.try_into()?;
        let scale = (width / across as f32, height / down as f32);
        let spots = spots(&sure.to_vec(), across);
        Ok(spots.iter().filter_map(|spot| line(spot, scale)).collect())
    }
}

/// All points that belong together, for every line.
#[allow(clippy::cast_precision_loss, reason = "sides of pictures are small numbers")]
fn spots(sure: &[f32], across: usize) -> Vec<Vec<(f32, f32)>> {
    let mut is_left: Vec<_> = sure.iter().map(|sure| *sure > POINT).collect();
    let mut spots = Vec::new();
    let mut take = |at: usize| is_left.get_mut(at).is_some_and(std::mem::take);
    for start in 0..sure.len() {
        if !take(start) {
            continue;
        }
        let (mut spot, mut next) = (vec![start], 0);
        while let Some(&at) = spot.get(next) {
            next += 1;
            let column = at % across;
            let left = (column > 0).then(|| at - 1);
            let right = (column + 1 < across).then_some(at + 1);
            let around = [left, right, at.checked_sub(across), Some(at + across)];
            spot.extend(around.into_iter().flatten().filter(|at| take(*at)));
        }
        let all: f32 = spot.iter().filter_map(|at| sure.get(*at)).sum();
        if spot.len() >= 10 && all / spot.len() as f32 >= LINE {
            let point = |at: &usize| ((at % across) as f32, (at / across) as f32);
            spots.push(spot.iter().map(point).collect());
        }
    }
    spots
}

/// The box around these points that lies like the line itself.
#[allow(clippy::cast_precision_loss, reason = "sides of pictures are small numbers")]
fn line(spot: &[(f32, f32)], scale: (f32, f32)) -> Option<Line> {
    let points: Vec<_> = spot.iter().map(|(x, y)| (x * scale.0, y * scale.1)).collect();
    let many = points.len() as f32;
    let all = points.iter().fold((0.0, 0.0), |all, (x, y)| (all.0 + x, all.1 + y));
    let (x, y) = (all.0 / many, all.1 / many);
    let (mut wide, mut high, mut both) = (0.0, 0.0, 0.0);
    for point in &points {
        let (right, down) = (point.0 - x, point.1 - y);
        wide += right * right;
        high += down * down;
        both += right * down;
    }
    // Its ends along this way, and across it.
    let ends = |(cos, sin): (f32, f32)| {
        let mut ends = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for point in &points {
            let (right, down) = (point.0 - x, point.1 - y);
            let (along, across) = (right * cos + down * sin, down * cos - right * sin);
            ends.0 = ends.0.min(along);
            ends.1 = ends.1.max(along);
            ends.2 = ends.2.min(across);
            ends.3 = ends.3.max(across);
        }
        ends
    };
    let (sin, cos) = (0.5 * (2.0 * both).atan2(wide - high)).sin_cos();
    let mut along = if cos < 0.0 { (-cos, -sin) } else { (cos, sin) };
    let mut around = ends(along);
    // For a single letter nobody knows where it goes.
    if around.1 - around.0 < 2.0 * (around.3 - around.2) {
        along = (1.0, 0.0);
        around = ends(along);
    }
    let (length, height) = (around.1 - around.0 + scale.0, around.3 - around.2 + scale.1);
    let (right, down) = (f32::midpoint(around.0, around.1), f32::midpoint(around.2, around.3));
    let grow = GROW * length * height / (length + height);
    (height >= 3.0).then_some(Line {
        middle: (x + right * along.0 - down * along.1, y + right * along.1 + down * along.0),
        along,
        length: length + grow,
        height: height + grow,
    })
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "places in pictures are small numbers"
)]
impl Line {
    /// How far down on the page.
    pub const fn top(&self) -> f32 {
        self.middle.1
    }

    /// It goes up or down, so the page lies on its side.
    pub const fn is_upright(&self) -> bool {
        self.along.1.abs() > self.along.0
    }

    /// The line alone, straight and always as high. Some letters are read better if they are wider.
    pub fn cut(&self, from: &RgbImage, wider: f32) -> RgbImage {
        let down = self.height / HEIGHT as f32;
        let width = (self.length / down * wider).ceil().clamp(8.0, WIDEST);
        let right = self.length / width;
        // Several points for one if it gets smaller, or thin letters lose their lines.
        let many = down.ceil().clamp(1.0, 4.0);
        let parts: Vec<f32> = (0..many as u8).map(|it| (f32::from(it) + 0.5) / many).collect();
        RgbImage::from_fn(width as u32, HEIGHT, |x, y| {
            let mut sum = [0.0; 3];
            for part in &parts {
                let across = (y as f32 + part) * down - self.height / 2.0;
                for part in &parts {
                    let along = (x as f32 + part) * right - self.length / 2.0;
                    let point = (
                        self.middle.0 + self.along.0 * along - self.along.1 * across,
                        self.middle.1 + self.along.1 * along + self.along.0 * across,
                    );
                    for (sum, one) in sum.iter_mut().zip(between(from, point)) {
                        *sum += one;
                    }
                }
            }
            image::Rgb(sum.map(|sum| (sum / (many * many)) as u8))
        })
    }
}

/// The colour at a place between four pixels.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "places in pictures are small numbers"
)]
fn between(picture: &RgbImage, (x, y): (f32, f32)) -> [f32; 3] {
    let last = |side: u32| side.saturating_sub(1) as f32;
    let (x, y) = (x.clamp(0.0, last(picture.width())), y.clamp(0.0, last(picture.height())));
    let mut colour = [0.0; 3];
    for (right, across) in [(0, 1.0 - x.fract()), (1, x.fract())] {
        for (below, down) in [(0, 1.0 - y.fract()), (1, y.fract())] {
            let pixel = picture.get_pixel_checked(x as u32 + right, y as u32 + below);
            // At the last pixel nothing comes from the one after it.
            let Some(image::Rgb(pixel)) = pixel else { continue };
            for (colour, one) in colour.iter_mut().zip(pixel) {
                *colour += f32::from(*one) * across * down;
            }
        }
    }
    colour
}
