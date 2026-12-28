//! What a photo knows about itself: when it was taken, with what, and where.

use std::fs::File;
use std::io::{BufReader, Write};

use exif::{Exif, In, Rational, Reader, Tag, Value};
use image::ImageReader;
use image::metadata::Orientation;
use serde::Serialize;

use crate::Result;
use crate::pictures::again;
use crate::read::{Kind, kind_of};

/// Every town with more than 5,000 people: its country, where it is, and its name. Made from
/// `cities5000` of geonames.org (CC BY 4.0).
const TOWNS: &str = include_str!("towns.tsv");
/// So many kilometres are between two degrees, from north to south.
const DEGREE: f64 = 111.2;
/// Out at sea, no town says where it is.
const FAR: f64 = 150.0;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Photo {
    width: Option<u32>,
    height: Option<u32>,
    /// As the clock of the camera showed it.
    taken_at: Option<String>,
    camera: Option<String>,
    lens: Option<String>,
    aperture: Option<f64>,
    /// In seconds.
    exposure: Option<f64>,
    iso: Option<u32>,
    /// In millimetres, as on an old camera with film.
    focal_length: Option<u32>,
    place: Option<Place>,
}

#[derive(Serialize)]
struct Place {
    latitude: f64,
    longitude: f64,
    town: Option<Town>,
}

#[derive(Serialize)]
struct Town {
    name: String,
    /// Its two letters, such as "MY".
    country: String,
    kilometres: f64,
}

pub fn about(file: &File, out: impl Write) -> Result<()> {
    let kind = kind_of(file)?;
    let mut photo = Photo::default();
    let exif = Reader::new().read_from_container(&mut BufReader::new(again(file)?)).ok();
    if let Kind::Photo(format) = kind {
        let size = ImageReader::with_format(BufReader::new(again(file)?), format);
        (photo.width, photo.height) = size.into_dimensions().ok().unzip();
    } else if !matches!(kind, Kind::Heic) {
        return Err("not a picture".into());
    }
    if let Some(exif) = exif {
        photo.read(&exif);
    }
    Ok(serde_json::to_writer(out, &photo)?)
}

impl Photo {
    fn read(&mut self, exif: &Exif) {
        let uint = |tag| exif.get_field(tag, In::PRIMARY)?.value.get_uint(0);
        self.width = self.width.or_else(|| uint(Tag::PixelXDimension));
        self.height = self.height.or_else(|| uint(Tag::PixelYDimension));
        let turned = uint(Tag::Orientation).and_then(|turn| u8::try_from(turn).ok());
        let is_sideways = turned.and_then(Orientation::from_exif).is_some_and(|turn| {
            use Orientation::{Rotate90, Rotate90FlipH, Rotate270, Rotate270FlipH};
            matches!(turn, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
        });
        if is_sideways {
            (self.width, self.height) = (self.height, self.width);
        }
        self.taken_at = text(exif, Tag::DateTimeOriginal).as_deref().and_then(moment);
        self.camera = camera(text(exif, Tag::Make), text(exif, Tag::Model));
        self.lens = text(exif, Tag::LensModel);
        self.aperture = number(exif, Tag::FNumber);
        self.exposure = number(exif, Tag::ExposureTime);
        self.iso = uint(Tag::PhotographicSensitivity);
        self.focal_length = uint(Tag::FocalLengthIn35mmFilm).filter(|length| *length > 0);
        self.place = place(exif);
    }
}

fn text(exif: &Exif, tag: Tag) -> Option<String> {
    let Value::Ascii(parts) = &exif.get_field(tag, In::PRIMARY)?.value else { return None };
    let text = String::from_utf8_lossy(parts.first()?);
    let text: String = text.trim_matches(['\0', ' ']).chars().take(100).collect();
    (!text.is_empty()).then_some(text)
}

fn number(exif: &Exif, tag: Tag) -> Option<f64> {
    let Value::Rational(numbers) = &exif.get_field(tag, In::PRIMARY)?.value else { return None };
    numbers.first().map(Rational::to_f64).filter(|number| number.is_finite() && *number > 0.0)
}

/// "2026:05:06 07:08:09" is "2026-05-06T07:08:09". A camera that nobody has set says only zeros.
fn moment(text: &str) -> Option<String> {
    let (day, time) = text.split_once(' ')?;
    let parts: Vec<u32> =
        day.split(':').chain(time.split(':')).map_while(|it| it.parse().ok()).collect();
    let [year, month @ 1..=12, day @ 1..=31, hour @ 0..=23, minute @ 0..=59, second @ 0..=60] =
        parts[..]
    else {
        return None;
    };
    (year > 1800)
        .then(|| format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"))
}

/// Many write their own name twice: "Canon" and "Canon EOS R6".
fn camera(make: Option<String>, model: Option<String>) -> Option<String> {
    let (Some(make), Some(model)) = (&make, &model) else { return model.or(make) };
    let first = make.split(' ').next().unwrap_or_default().to_lowercase();
    if model.to_lowercase().starts_with(&first) {
        Some(model.clone())
    } else {
        Some(format!("{make} {model}"))
    }
}

fn place(exif: &Exif) -> Option<Place> {
    let degrees = |tag, side, negative: &str| {
        let Value::Rational(parts) = &exif.get_field(tag, In::PRIMARY)?.value else { return None };
        let parts = parts.iter().map(Rational::to_f64).zip([1.0, 60.0, 3600.0]);
        let degrees: f64 = parts.map(|(part, by)| part / by).sum();
        let is_negative = text(exif, side)?.eq_ignore_ascii_case(negative);
        Some(if is_negative { -degrees } else { degrees })
    };
    let latitude = degrees(Tag::GPSLatitude, Tag::GPSLatitudeRef, "S")?;
    let longitude = degrees(Tag::GPSLongitude, Tag::GPSLongitudeRef, "W")?;
    let is_real = latitude.abs() <= 90.0 && longitude.abs() <= 180.0;
    // Exactly here is only water. It means that the phone did not know.
    let is_known = latitude != 0.0 || longitude != 0.0;
    (is_real && is_known).then(|| Place { latitude, longitude, town: town(latitude, longitude) })
}

/// The nearest one.
fn town(latitude: f64, longitude: f64) -> Option<Town> {
    let narrow = latitude.to_radians().cos(); // the way around the world is shorter up there
    let town = |line: &'static str| {
        let mut parts = line.split('\t');
        let country = parts.next()?;
        let north = parts.next()?.parse::<f64>().ok()? - latitude;
        let east = (parts.next()?.parse::<f64>().ok()? - longitude).abs();
        let far = north.hypot(east.min(360.0 - east) * narrow) * DEGREE;
        Some((far, parts.next()?, country))
    };
    let nearest = TOWNS.lines().filter_map(town).min_by(|a, b| a.0.total_cmp(&b.0));
    let (kilometres, name, country) = nearest.filter(|(far, ..)| *far <= FAR)?;
    Some(Town { name: name.into(), country: country.into(), kilometres })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_town() {
        let near = |latitude, longitude| town(latitude, longitude).map(|it| (it.name, it.country));
        assert_eq!(near(21.42, 39.83), Some(("Makkah".into(), "SA".into())));
        assert_eq!(near(59.91, 10.75), Some(("Oslo".into(), "NO".into())));
        assert_eq!(near(-40.0, -130.0), None, "only water");
        // The first and the last degree are neighbours.
        assert!(town(-16.8, -179.98).is_some_and(|it| it.country == "FJ" && it.kilometres < 100.0));
        assert_eq!(TOWNS.lines().count(), 64_816);
    }

    #[test]
    fn strange_cameras() {
        assert_eq!(moment("2026:05:06 07:08:09").as_deref(), Some("2026-05-06T07:08:09"));
        for nothing in
            ["0000:00:00 00:00:00", "    :  :     :  :  ", "yesterday", "2026:13:01 00:00:00"]
        {
            assert_eq!(moment(nothing), None, "{nothing}");
        }
        let camera =
            |make: &str, model: &str| camera(Some(make.into()), Some(model.into())).unwrap();
        assert_eq!(camera("Canon", "Canon EOS R6"), "Canon EOS R6");
        assert_eq!(camera("NIKON CORPORATION", "NIKON D750"), "NIKON D750");
        assert_eq!(camera("Google", "Pixel 9"), "Google Pixel 9");
    }
}
