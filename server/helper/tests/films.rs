//! Plays films with the real program, as the server does, and looks at what a browser would get.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::fs::{self, File};
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use tempfile::NamedTempFile;

/// Three seconds of something that moves, with a tone, made like this.
fn film(how: &str, ending: &str) -> NamedTempFile {
    film_of("testsrc=size=320x240:rate=10", how, ending)
}

fn film_of(picture: &str, how: &str, ending: &str) -> NamedTempFile {
    let film = tempfile::Builder::new().suffix(ending).tempfile().unwrap();
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-v", "error", "-y", "-f", "lavfi", "-i", picture]);
    ffmpeg.args(["-f", "lavfi", "-i", "sine=sample_rate=44100", "-t", "3", "-g", "20"]);
    assert!(ffmpeg.args(how.split_whitespace()).arg(film.path()).status().unwrap().success());
    film
}

fn helper(job: &[&str], film: &Path) -> Option<Vec<u8>> {
    let mut helper = Command::new(env!("CARGO_BIN_EXE_raff-helper"));
    helper.args([job[0], "600"]).args(&job[1..]);
    let path = std::env::var("PATH").unwrap(); // where ffmpeg is
    helper.env_clear().env("PATH", path).stdin(File::open(film).unwrap());
    let answer = helper.output().unwrap();
    answer.status.success().then_some(answer.stdout)
}

fn look(film: &Path) -> Option<Value> {
    helper(&["film"], film).map(|about| serde_json::from_slice(&about).unwrap())
}

/// What a browser gets.
#[derive(Debug)]
struct Played {
    file: NamedTempFile,
    /// Codec, colours, width and height.
    picture: Option<(String, String, i64, i64)>,
    /// When the picture and the sound begin.
    begins: (Option<f64>, Option<f64>),
}

fn play(film: &Path, from: &str) -> Played {
    let about = look(film).unwrap();
    let file = NamedTempFile::new().unwrap();
    fs::write(&file, helper(&["play", from, &about.to_string()], film).unwrap()).unwrap();
    let ffprobe = Command::new("ffprobe")
        .args(["-v", "error", "-of", "json", "-show_streams", "-show_packets"])
        .arg(file.path())
        .output()
        .unwrap();
    let all: Value = serde_json::from_slice(&ffprobe.stdout).unwrap();
    let streams = all["streams"].as_array().unwrap();
    let of = |kind: &str| streams.iter().find(|stream| stream["codec_type"] == kind);
    let begins = |kind: &str| {
        let packets = all["packets"].as_array().unwrap().iter();
        let mut times = packets
            .filter(|packet| packet["codec_type"] == kind)
            .map(|packet| packet["pts_time"].as_str().unwrap().parse::<f64>().unwrap());
        times.next()
    };
    let text = |it: &Value| it.as_str().unwrap().to_owned();
    if let Some(sound) = of("audio") {
        assert_eq!((&sound["codec_name"], &sound["channels"]), (&json!("aac"), &json!(2)));
    }
    let picture = of("video").map(|it| {
        let side = |side: &str| it[side].as_i64().unwrap();
        (text(&it["codec_name"]), text(&it["pix_fmt"]), side("width"), side("height"))
    });
    Played { picture, begins: (begins("video"), begins("audio")), file }
}

/// All times are a second later than in the film, and a sound begins up to a moment before.
#[track_caller]
fn assert_begins(what: &str, is: Option<f64>, wanted: f64) {
    let is = is.unwrap() - 1.0;
    assert!(is > wanted - 0.03 && is < wanted + 0.11, "{what}: {is} is not {wanted}");
}

#[test]
fn films_that_browsers_do_not_know() {
    for (how, ending) in [
        ("-c:v mpeg4 -c:a mp3", ".avi"),
        ("-c:v msmpeg4 -c:a mp3", ".avi"),
        ("-c:v wmv2 -c:a wmav2", ".wmv"),
        ("-c:v flv -c:a mp3", ".flv"),
        ("-c:v mpeg2video -c:a mp2", ".mpg"),
        ("-c:v libx264 -c:a aac", ".ts"),
        ("-c:v libx265 -x265-params log-level=error -c:a eac3", ".mov"),
        ("-c:v prores -c:a pcm_s16le", ".mov"),
        ("-c:v libtheora -c:a libvorbis", ".ogv"),
        ("-c:v libx264 -pix_fmt yuv444p -c:a dca -strict -2", ".mkv"),
    ] {
        let film = film(how, ending);
        let about = look(film.path()).unwrap();
        assert_eq!((&about["isCopied"], &about["hasSound"]), (&json!(false), &json!(true)));
        assert!((about["seconds"].as_f64().unwrap() - 3.0).abs() < 0.2, "{how}: {about}");
        let picture = Some(("h264".into(), "yuv420p".into(), 320, 240));
        for (from, wanted) in [("0", 0.0), ("1.5", 1.5)] {
            let played = play(film.path(), from);
            assert_eq!(played.picture, picture, "{how}");
            assert_begins(how, played.begins.0, wanted);
            assert_begins(how, played.begins.1, wanted);
        }
    }
}

/// Its picture is what every browser knows, and only its sound is not. Then this costs nearly nothing.
#[test]
fn a_picture_that_is_only_passed_on() {
    let film = film("-c:v libx264 -pix_fmt yuv420p -c:a ac3 -ac 6", ".mkv");
    let about = look(film.path()).unwrap();
    assert_eq!((&about["isCopied"], &about["megabytes"]), (&json!(true), &json!(177)), "if not");
    let played = play(film.path(), "2.5");
    assert_begins("picture", played.begins.0, 2.0); // where the picture can begin
    assert_begins("sound", played.begins.1, 2.5);
}

/// Nothing plays before the first piece is whole.
#[test]
fn it_comes_in_small_pieces() {
    for how in ["-c:v mpeg4 -c:a mp3", "-c:v libx264 -pix_fmt yuv420p -c:a ac3"] {
        let played = play(film(how, ".mkv").path(), "0");
        let film = fs::read(played.file.path()).unwrap();
        let pieces = film.windows(4).filter(|name| name == b"moof").count();
        assert!(pieces >= 10, "{how}: 3 seconds in {pieces} pieces");
    }
}

/// A browser waits for ever where there is only a picture.
#[test]
fn a_sound_that_begins_later() {
    for how in ["-c:v mpeg4 -c:a mp3", "-c:v libx264 -pix_fmt yuv420p -g 1 -c:a ac3"] {
        let film = film(&format!("{how} -af asetpts=PTS+2/TB"), ".mkv");
        for (from, wanted) in [("0", 0.0), ("1", 1.0), ("2.5", 2.5)] {
            let played = play(film.path(), from);
            assert_begins(how, played.begins.0, wanted);
            assert_begins(how, played.begins.1, wanted);
        }
    }
}

#[test]
fn songs() {
    let song = film("-vn -c:a wmav2", ".wma");
    let played = play(song.path(), "1.5");
    assert_eq!((played.picture, played.begins.0), (None, None));
    assert_begins("song", played.begins.1, 1.5);
    // A cover is not a film.
    let song = film("-c:v mjpeg -frames:v 1 -disposition:v attached_pic -c:a alac", ".m4a");
    assert_eq!(play(song.path(), "0").picture, None);
}

#[test]
fn what_is_no_film() {
    for bytes in [&b"only words"[..], b"", b"RIFF\0\0\0\0AVI LIST"] {
        let file = NamedTempFile::new().unwrap();
        fs::write(&file, bytes).unwrap();
        assert!(look(file.path()).is_none());
    }
}

/// The colour in the middle of its first picture.
fn colour(played: &Played) -> Vec<u8> {
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-v", "error", "-i"]).arg(played.file.path());
    ffmpeg.args(["-vf", "crop=2:2,scale=1:1", "-frames:v", "1", "-f", "rawvideo"]);
    ffmpeg.args(["-pix_fmt", "rgb24", "-"]).output().unwrap().stdout
}

/// A phone films brighter than a screen can be. Without a change, everything would be grey.
#[test]
fn colours_of_a_new_phone() {
    for (transfer, options) in [("arib-std-b67", "hdr10=0"), ("smpte2084", "hdr10=1")] {
        let red = format!(
            "color=red:size=320x240:rate=10,format=gbrp,\
             setparams=color_primaries=bt709:color_trc=bt709:colorspace=gbr:range=pc,\
             zscale=t=linear:npl=203,format=gbrpf32le,\
             zscale=t={transfer}:p=bt2020:m=bt2020nc:r=tv:npl=203,format=yuv420p10le"
        );
        let how = format!(
            "-c:v libx265 -tag:v hvc1 -c:a aac -x265-params \
             log-level=error:colorprim=bt2020:transfer={transfer}:colormatrix=bt2020nc:{options}"
        );
        let colour = colour(&play(film_of(&red, &how, ".mov").path(), "0"));
        assert!(colour[0] > 200 && colour[1] < 60 && colour[2] < 60, "{transfer}: {colour:?}");
    }
}

#[test]
fn it_never_gets_bigger_than_a_screen() {
    let size = |size: &str, how: &str| {
        let big = film_of(&format!("color=red:size={size}:rate=5"), how, ".mkv");
        let (_, _, width, height) = play(big.path(), "0").picture.unwrap();
        (width, height)
    };
    assert_eq!(size("3840x2160", "-c:v mpeg4 -c:a mp3"), (1920, 1080));
    assert_eq!(size("1080x2340", "-c:v mpeg4 -c:a mp3"), (886, 1920));
    // The pixels of a DVD are not square.
    assert_eq!(size("720x576", "-c:v mpeg4 -vf setsar=64/45 -c:a mp3"), (1024, 576));
}
