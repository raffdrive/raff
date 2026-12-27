//! Changes pictures with the real program, as the server does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::fs::File;
use std::io::{Cursor, Seek, Write};
use std::process::Command;

use exif::experimental::Writer;
use exif::{Field, In, Reader, Tag, Value};
use image::codecs::gif::GifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageEncoder, ImageFormat, Rgb, RgbImage, load_from_memory};
use img_parts::ImageEXIF;
use img_parts::webp::WebP;
use serde_json::{Value as Json, json};

const RED: Rgb<u8> = Rgb([200, 0, 0]);
const GREEN: Rgb<u8> = Rgb([0, 200, 0]);
const BLUE: Rgb<u8> = Rgb([0, 0, 200]);
const WHITE: Rgb<u8> = Rgb([255, 255, 255]);

/// Red and green above, blue and white below.
fn picture(width: u32, height: u32) -> DynamicImage {
    let colour = |x, y| match (x < width / 2, y < height / 2) {
        (true, true) => RED,
        (false, true) => GREEN,
        (true, false) => BLUE,
        (false, false) => WHITE,
    };
    RgbImage::from_fn(width, height, colour).into()
}

fn bytes_of(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

fn edit(bytes: &[u8], how: &Json) -> Option<Vec<u8>> {
    let mut file: File = tempfile::tempfile().unwrap();
    file.write_all(bytes).unwrap();
    file.rewind().unwrap();
    let mut helper = Command::new(env!("CARGO_BIN_EXE_raff-helper"));
    let path = std::env::var("PATH").unwrap(); // where ffmpeg is
    let mut all = json!({ "isMirrored": false, "turns": 0, "crop": null, "width": null });
    all.as_object_mut().unwrap().extend(how.as_object().unwrap().clone());
    helper.args(["edit", "200", &all.to_string()]).env_clear().env("PATH", path).stdin(file);
    let answer = helper.output().unwrap();
    answer.status.success().then_some(answer.stdout)
}

/// The colours near the four corners, and its size.
fn corners(bytes: &[u8]) -> ([Rgb<u8>; 4], (u32, u32)) {
    let image = load_from_memory(bytes).unwrap().into_rgb8();
    let (width, height) = image.dimensions();
    let at = |x: u32, y: u32| {
        let pixel = image.get_pixel(x * width / 10, y * height / 10);
        let is_near = |other: &Rgb<u8>| (0..3).all(|at| pixel[at].abs_diff(other[at]) < 40);
        [RED, GREEN, BLUE, WHITE].into_iter().find(is_near).unwrap_or(*pixel)
    };
    ([at(1, 1), at(8, 1), at(1, 8), at(8, 8)], (width, height))
}

#[test]
fn every_kind_stays_what_it_is() {
    let picture = picture(60, 40);
    for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP] {
        let bytes = bytes_of(&picture, format);
        let edited = |how| {
            let bytes = edit(&bytes, &how).unwrap();
            assert_eq!(image::guess_format(&bytes).unwrap(), format);
            corners(&bytes)
        };
        assert_eq!(edited(json!({})), ([RED, GREEN, BLUE, WHITE], (60, 40)));
        assert_eq!(edited(json!({ "turns": 1 })), ([BLUE, RED, WHITE, GREEN], (40, 60)));
        assert_eq!(edited(json!({ "turns": 3 })), ([GREEN, WHITE, RED, BLUE], (40, 60)));
        assert_eq!(edited(json!({ "isMirrored": true })), ([GREEN, RED, WHITE, BLUE], (60, 40)));
        let both = json!({ "isMirrored": true, "turns": 1 });
        assert_eq!(edited(both), ([WHITE, GREEN, BLUE, RED], (40, 60)));
        assert_eq!(edited(json!({ "width": 30 })), ([RED, GREEN, BLUE, WHITE], (30, 20)));
        assert_eq!(edited(json!({ "width": 600 })).1, (60, 40), "never bigger");
        // The crop is about the picture as it stands then.
        let crop = json!({ "left": 0.0, "top": 0.5, "width": 0.5, "height": 0.5 });
        let how = json!({ "turns": 1, "crop": crop, "width": 10 });
        assert_eq!(edited(how), ([WHITE; 4], (10, 15)));
    }
}

#[test]
fn strange_wishes_do_no_harm() {
    let bytes = bytes_of(&picture(60, 40), ImageFormat::Png);
    let crop = |left: f64, width: f64| {
        let crop = json!({ "left": left, "top": -7.0, "width": width, "height": 9.0 });
        corners(&edit(&bytes, &json!({ "crop": crop })).unwrap()).1
    };
    assert_eq!(crop(0.5, 1.0), (30, 40));
    assert_eq!(crop(1.0, 0.0), (1, 40));
    assert_eq!(crop(-1e300, 1e300), (60, 40));
    assert_eq!(corners(&edit(&bytes, &json!({ "width": 0 })).unwrap()).1, (1, 1));
    assert_eq!(corners(&edit(&bytes, &json!({ "turns": 255 })).unwrap()).1, (40, 60));
}

fn field(tag: Tag, value: Value) -> Field {
    Field { tag, ifd_num: In::PRIMARY, value }
}

#[test]
fn a_photo_keeps_its_date_and_loses_its_hidden_picture() {
    let old = bytes_of(&picture(20, 20), ImageFormat::Jpeg);
    let date = Value::Ascii(vec![b"2026:12:27 10:00:00".to_vec()]);
    // As every phone does it: the picture lies there as the camera was held.
    for (orientation, expected) in [
        (1, ([BLUE, RED, WHITE, GREEN], (40, 60))),
        (6, ([WHITE, BLUE, GREEN, RED], (60, 40))),
        (3, ([GREEN, WHITE, RED, BLUE], (40, 60))),
        (5, ([GREEN, RED, WHITE, BLUE], (60, 40))),
    ] {
        let fields = [
            field(Tag::Orientation, Value::Short(vec![orientation])),
            field(Tag::DateTimeOriginal, date.clone()),
        ];
        let mut exif = Writer::new();
        fields.iter().for_each(|field| exif.push_field(field));
        exif.set_jpeg(&old, In::THUMBNAIL);
        let mut about = Cursor::new(Vec::new());
        exif.write(&mut about, true).unwrap();
        let mut photo = Vec::new();
        let mut to = JpegEncoder::new_with_quality(&mut photo, 95);
        to.set_exif_metadata(about.into_inner()).unwrap();
        picture(60, 40).write_with_encoder(to).unwrap();
        let jpegs = |bytes: &[u8]| bytes.windows(3).filter(|it| it == b"\xff\xd8\xff").count();
        assert_eq!(jpegs(&photo), 2);

        let new = edit(&photo, &json!({ "turns": 1 })).unwrap();
        assert_eq!(corners(&new), expected, "held like {orientation}");
        assert_eq!(jpegs(&new), 1);
        let exif = Reader::new().read_from_container(&mut Cursor::new(new)).unwrap();
        let taken = exif.get_field(Tag::DateTimeOriginal, In::PRIMARY).unwrap();
        assert_eq!(taken.display_value().to_string(), "2026-12-27 10:00:00");
        assert!(exif.get_field(Tag::Orientation, In::PRIMARY).is_none());
    }
}

/// When it was taken, and nothing else.
fn dated() -> Vec<u8> {
    let mut exif = Writer::new();
    let date = field(Tag::DateTimeOriginal, Value::Ascii(vec![b"2026:12:27 10:00:00".to_vec()]));
    exif.push_field(&date);
    let mut about = Cursor::new(Vec::new());
    exif.write(&mut about, false).unwrap();
    about.into_inner()
}

#[test]
fn photos_of_every_phone_keep_their_date() {
    // The date lies at the end of the photo of an iPhone, and its length before the list of names.
    let mut phone = include_bytes!("files/phone.heic").to_vec();
    let tiff = phone.windows(4).position(|it| it == b"MM\0*").unwrap();
    phone.truncate(tiff);
    phone.extend(dated());
    let list = phone.windows(4).position(|it| it == b"iinf").unwrap();
    let length = u32::try_from(10 + dated().len()).unwrap();
    phone[list - 8..list - 4].copy_from_slice(&length.to_be_bytes());

    let small = bytes_of(&picture(60, 40), ImageFormat::WebP);
    let mut webp = WebP::from_bytes(small.into()).unwrap();
    webp.set_exif(Some(dated().into()));
    for photo in [phone, webp.encoder().bytes().to_vec()] {
        let new = edit(&photo, &json!({ "turns": 1 })).unwrap();
        load_from_memory(&new).unwrap();
        let exif = Reader::new().read_from_container(&mut Cursor::new(new)).unwrap();
        let taken = exif.get_field(Tag::DateTimeOriginal, In::PRIMARY).unwrap();
        assert_eq!(taken.display_value().to_string(), "2026-12-27 10:00:00");
    }
}

#[test]
fn what_no_browser_shows_becomes_a_jpeg() {
    let phone = include_bytes!("files/phone.heic");
    let new = edit(phone, &json!({ "turns": 1 })).unwrap();
    assert_eq!(image::guess_format(&new).unwrap(), ImageFormat::Jpeg);
    let tiff = bytes_of(&picture(60, 40).into_rgba8().into(), ImageFormat::Tiff);
    let new = edit(&tiff, &json!({})).unwrap();
    assert_eq!(image::guess_format(&new).unwrap(), ImageFormat::Jpeg);
    assert_eq!(corners(&new), ([RED, GREEN, BLUE, WHITE], (60, 40)));
}

#[test]
fn what_is_no_picture_or_moves_stays() {
    assert!(edit(b"only words", &json!({})).is_none());
    assert!(edit(include_bytes!("files/letter.pdf"), &json!({})).is_none());
    let mut gif = Vec::new();
    let frame = image::Frame::new(picture(60, 40).into_rgba8());
    GifEncoder::new(&mut gif).encode_frames([frame.clone(), frame]).unwrap();
    assert!(edit(&gif, &json!({})).is_none());
    let half = bytes_of(&picture(60, 40), ImageFormat::Png);
    assert!(edit(&half[..half.len() / 2], &json!({})).is_none());
}
