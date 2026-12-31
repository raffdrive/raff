//! Films and songs for browsers that do not play them as they are. First somebody asks what is in one,
//! and then they get it as H.264 and AAC, from any moment on.

use std::fs::File;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::thread;

use rustix::process::{Resource, Rlimit, setrlimit};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::pictures::again;

/// How somebody gets it. The server gives this back to us as it was.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Film {
    /// How long it is. Some do not say it.
    pub seconds: Option<f64>,
    pub has_picture: bool,
    has_sound: bool,
    /// Every browser knows this kind of picture. Then the server only has to pass it on.
    is_copied: bool,
    /// So much memory it needs to change the picture, about.
    megabytes: u32,
    /// What else has to happen to the picture.
    filter: String,
    /// So many seconds before a moment somebody has to begin to read, to have its picture.
    run_up: f64,
}

#[derive(Deserialize)]
struct Probed {
    streams: Vec<Stream>,
    format: Format,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Format {
    format_name: String,
    duration: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Stream {
    codec_type: String,
    codec_name: String,
    pix_fmt: String,
    width: u32,
    height: u32,
    field_order: Option<String>,
    color_transfer: Option<String>,
    color_primaries: Option<String>,
    color_space: Option<String>,
    disposition: Disposition,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Disposition {
    /// The cover of a song.
    attached_pic: u8,
}

fn probe(file: &File) -> Result<Probed> {
    let wanted = "format=format_name,duration:stream=codec_type,codec_name,pix_fmt,width,\
                  height,field_order,color_transfer,color_primaries,color_space:\
                  stream_disposition=attached_pic";
    let mut ffprobe = Command::new("ffprobe");
    ffprobe.args(["-v", "error", "-show_entries", wanted, "-of", "json", "-fd", "0", "fd:"]);
    let answer = ffprobe.stdin(again(file)?.try_clone()?).output()?;
    Ok(serde_json::from_slice(&answer.stdout)?)
}

impl Probed {
    fn picture(&self) -> Option<&Stream> {
        self.streams.iter().find(|it| it.codec_type == "video" && !it.is_cover())
    }
}

/// What is in it.
pub fn look(file: &File, mut out: impl Write) -> Result<()> {
    let probed = probe(file)?;
    let (picture, Probed { streams, format }) = (probed.picture(), &probed);
    let is_copied = picture.is_none_or(|picture| picture.is_known(&format.format_name));
    let film = Film {
        seconds: format.duration.as_deref().and_then(|it| it.parse().ok()),
        has_picture: picture.is_some(),
        has_sound: streams.iter().any(|it| it.codec_type == "audio"),
        is_copied,
        megabytes: picture.map_or(100, Stream::megabytes),
        filter: picture.map(Stream::filter).unwrap_or_default(),
        // These have no list of their pictures, and most pictures only say what changed since the one
        // before.
        run_up: if ["mpeg", "mpegts", "ogg"].contains(&&*format.format_name) { 10.0 } else { 0.0 },
    };
    if !film.has_picture && !film.has_sound {
        return Err("nothing to see and nothing to hear".into());
    }
    Ok(serde_json::to_writer(&mut out, &film)?)
}

impl Stream {
    fn is_cover(&self) -> bool {
        self.disposition.attached_pic == 1
    }

    fn is_known(&self, container: &str) -> bool {
        // An AVI does not say when each picture is shown, and what comes from TV can change in the
        // middle.
        let is_clear = !container.contains("avi") && !container.contains("mpeg");
        let is_whole = self.field_order.as_deref().is_none_or(|it| it == "progressive");
        let is_usual = matches!(self.pix_fmt.as_str(), "yuv420p" | "yuvj420p");
        self.codec_name == "h264" && is_clear && is_whole && is_usual
    }

    /// Measured with many kinds: 150 for a DVD, 380 in Full HD and 850 in 4K.
    fn megabytes(&self) -> u32 {
        170 + self.width.saturating_mul(self.height) / 10_000
    }

    fn filter(&self) -> String {
        // Old cameras and TV: two halves of a picture that belong to different moments. Then never
        // bigger than a usual screen, with square pixels.
        let mut filter = "bwdif=deint=interlaced,scale='min(1920,iw*sar)':'min(1920,ih)':\
                          force_original_aspect_ratio=decrease:force_divisible_by=2:reset_sar=1"
            .to_owned();
        if let Some(usual) = self.usual_colours() {
            filter = filter + "," + &usual;
        }
        filter + ",format=yuv420p"
    }

    /// For a film that is brighter than a usual screen can be, as from an iPhone. Without this it
    /// would be grey. 203 is how bright white paper is in such a film (ITU-R BT.2408).
    fn usual_colours(&self) -> Option<String> {
        let from = self.color_transfer.as_deref();
        let from = from.filter(|it| ["arib-std-b67", "smpte2084"].contains(it))?;
        let known = |it: &Option<String>, usual: &str| match it.as_deref() {
            Some(name @ ("bt2020" | "bt2020nc" | "bt709" | "smpte432")) => name.to_owned(),
            _ => usual.to_owned(),
        };
        let primaries = known(&self.color_primaries, "bt2020");
        let matrix = known(&self.color_space, "bt2020nc");
        Some(format!(
            "zscale=tin={from}:pin={primaries}:min={matrix}:t=linear:npl=203,format=gbrpf32le,\
             zscale=p=bt709,tonemap=mobius:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p"
        ))
    }
}

/// The filter for that, if this film needs one.
pub fn usual_colours(file: &File) -> Option<String> {
    probe(file).ok()?.picture()?.usual_colours()
}

/// From this second on, until its end or until nobody listens any more. Every time in it is one
/// second later than in the film, because its sound begins a little before 0.
pub fn play(file: &File, from: f64, film: &Film) -> Result<()> {
    // Its threads need little, and the stacks of all of them together would be a lot.
    let stack = Rlimit { current: Some(1024 * 1024), maximum: Some(1024 * 1024) };
    setrlimit(Resource::Stack, stack)?;
    let threads = thread::available_parallelism()?.get().min(4).to_string();
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-nostdin", "-v", "error", "-threads", &threads, "-filter_threads", &threads]);
    let begin = from - film.run_up;
    if begin > 0.0 {
        ffmpeg.args(["-ss", &begin.to_string()]);
    }
    ffmpeg.args(["-copyts", "-start_at_zero", "-fd", "0", "-i", "fd:"]);
    let mut later = 1.0;
    if film.run_up > 0.0 && from > 0.0 {
        ffmpeg.args(["-ss", &from.to_string()]);
        later += from; // what it leaves out at the beginning no longer counts
    }
    ffmpeg.args(["-map", "0:V:0?", "-map", "0:a:0?", "-map_metadata", "-1", "-map_chapters", "-1"]);
    if film.is_copied {
        ffmpeg.args(["-c:v", "copy"]);
    } else if film.has_picture {
        ffmpeg.args(["-vf", &film.filter, "-fpsmax", "60", "-threads", &threads]);
        ffmpeg.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-g", "120"]);
        // Somebody waits for the first picture. So it looks at only a few of the next ones before.
        ffmpeg.args(["-maxrate", "8M", "-bufsize", "16M", "-rc-lookahead", "5"]);
    }
    // A browser waits for ever where there is only a picture. So where the sound is missing, it is
    // silent. In two steps, because the beginning is counted in what comes in.
    let sound = format!(
        "aresample=48000,aresample=async=1:first_pts={}",
        (begin.max(0.0) * 48_000.0).round()
    );
    ffmpeg.args(["-c:a", "aac", "-af", &sound, "-ac", "2", "-b:a", "160k"]);
    // The only way to have the right times in it without a list of edits, which some browsers do not
    // read.
    ffmpeg.args(["-output_ts_offset", &later.to_string(), "-avoid_negative_ts", "disabled"]);
    ffmpeg.args(["-use_editlist", "0"]);
    ffmpeg.args(["-movflags", "delay_moov+default_base_moof+frag_discont"]);
    // Nothing plays before a whole piece is there: a quarter of a second.
    ffmpeg.args(["-frag_duration", "250000", "-f", "mp4", "pipe:1"]);
    Err(ffmpeg.stdin(again(file)?.try_clone()?).exec().into())
}
