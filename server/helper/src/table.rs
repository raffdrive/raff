//! One sheet of a table as text: from Excel, from OpenDocument, or with something between the values.
//! What does not fit is left out, and the answer says so.

use std::collections::HashMap;
use std::io::{BufReader, Read, Seek, Write};

use calamine::{
    Data, DataRef, DataType, Ods, Reader, Sheet, SheetType, SheetVisible, Style, Xls, Xlsb, Xlsx,
};
use csv::ByteRecord;
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::Serialize;
use ssfmt::{DateSystem, FormatOptions, NumberFormat};

use crate::Result;
use crate::documents::decoded;
use crate::pictures::again;
use crate::read::{Kind, kind_of};
use crate::unlock::Input;

/// So many lines somebody can look at. A browser cannot scroll much further either.
const ROWS: usize = 200_000;
/// No program has more columns.
const COLUMNS: usize = 16_384;
/// So many letters in all, and fewer if fewer lines are wanted.
const LETTERS: usize = 20_000_000;
/// The rest of a very long text is left out.
const LONG: usize = 5000;

/// What there is to say about it besides the lines.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct About {
    /// The names of all sheets. A file without sheets has none.
    sheets: Vec<String>,
    /// Which of them this is.
    sheet: usize,
    columns: Vec<Column>,
    /// The first line says what is in each column.
    has_head: bool,
    /// The file has more.
    is_cut: bool,
}

/// It writes every line as soon as the next one begins, so a big table needs little memory. A line is
/// as long as its last value, and after the last value there are no more lines.
struct Table {
    about: About,
    out: GzEncoder<Vec<u8>>,
    /// The line that is not written yet.
    line: Vec<String>,
    /// Its number.
    at: usize,
    head: Vec<String>,
    letters: usize,
    /// So many lines are wanted.
    most: usize,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Column {
    /// The letters of its longest value.
    width: usize,
    /// Most of it are numbers, and those stand below each other from the right.
    is_number: bool,
    #[serde(skip)]
    numbers: usize,
    #[serde(skip)]
    texts: usize,
}

pub fn table(file: &mut dyn Input, sheet: usize, most: usize, mut out: impl Write) -> Result<()> {
    let table = match kind_of(&mut *file)? {
        Kind::Zip => {
            if let Ok(book) = Xlsx::new(BufReader::new(again(&mut *file)?)) {
                excel(book, sheet, most)?
            } else if let Ok(book) = Xlsb::new(BufReader::new(again(&mut *file)?)) {
                other(book, sheet, most)?
            } else {
                other(Ods::new(BufReader::new(again(file)?))?, sheet, most)?
            }
        }
        Kind::OldOffice => other(Xls::new(BufReader::new(again(file)?))?, sheet, most)?,
        Kind::Text => plain(file, most)?,
        _ => return Err("not a table".into()),
    };
    // Only when everything went well, so that nobody sees half a table without knowing.
    Ok(out.write_all(&table.finish()?)?)
}

impl Table {
    fn new(most: usize) -> Result<Self> {
        let mut out = GzEncoder::new(Vec::new(), Compression::fast());
        out.write_all(b"{\"rows\":[")?;
        let (about, line, head) = (About::default(), Vec::new(), Vec::new());
        Ok(Self { about, out, line, at: 0, head, letters: 0, most: most.min(ROWS) })
    }

    /// Only the sheets that somebody would see. It also says the name of the wanted one.
    fn of<R: Read + Seek, B: Reader<R>>(
        book: &B,
        sheet: usize,
        most: usize,
    ) -> Result<(Self, String)> {
        let is_seen =
            |it: &&Sheet| it.typ == SheetType::WorkSheet && it.visible == SheetVisible::Visible;
        let sheets = book.sheets_metadata().iter().filter(is_seen);
        let sheets: Vec<_> = sheets.map(|it| it.name.clone()).collect();
        let name = sheets.get(sheet).ok_or("no such sheet")?.clone();
        let mut table = Self::new(most)?;
        (table.about.sheets, table.about.sheet) = (sheets, sheet);
        Ok((table, name))
    }

    /// The next value, from left to right and from top to bottom. No if nothing more fits.
    fn put(&mut self, row: usize, column: usize, text: &str, is_number: bool) -> Result<bool> {
        let text = text.trim_end();
        if text.is_empty() {
            return Ok(true);
        }
        if row >= self.most || self.letters >= LETTERS / ROWS * self.most {
            self.about.is_cut = true;
            return Ok(false);
        }
        if row < self.at || column >= COLUMNS {
            return Err("the values are in no order".into());
        }
        while self.at < row {
            self.write()?;
            self.out.write_all(b",")?;
            self.at += 1;
        }
        let mut text = text.to_owned();
        if let Some((end, _)) = text.char_indices().nth(LONG) {
            text.truncate(end);
            text.push('…');
        }
        if self.about.columns.len() <= column {
            self.about.columns.resize(column + 1, Column::default());
        }
        if let Some(about) = self.about.columns.get_mut(column) {
            about.width = about.width.max(text.chars().count());
            // The first line often says what is below it.
            if row > 0 {
                *(if is_number { &mut about.numbers } else { &mut about.texts }) += 1;
            }
        }
        // The empty places in front of it are written too.
        self.letters += text.len() + (column + 1).saturating_sub(self.line.len()) * 3;
        if self.line.len() <= column {
            self.line.resize(column + 1, String::new());
        }
        if let Some(place) = self.line.get_mut(column) {
            *place = text;
        }
        Ok(true)
    }

    fn write(&mut self) -> Result<()> {
        serde_json::to_writer(&mut self.out, &self.line)?;
        if self.at == 0 {
            self.head.append(&mut self.line);
        }
        self.line.clear();
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<u8>> {
        let has_more = self.at > 0;
        self.write()?;
        for column in &mut self.about.columns {
            column.is_number = column.numbers > column.texts;
        }
        let is_name = |text: &String| !text.is_empty() && !is_number(text);
        self.about.has_head = has_more
            && self.head.len() == self.about.columns.len()
            && self.head.iter().all(is_name);
        self.out.write_all(b"],")?;
        let about = serde_json::to_vec(&self.about)?;
        self.out.write_all(about.get(1..).unwrap_or_default())?; // without its "{"
        Ok(self.out.finish()?)
    }
}

/// The usual kind. It says how each number looks, and is read piece by piece.
fn excel(mut book: Xlsx<impl Read + Seek>, sheet: usize, most: usize) -> Result<Table> {
    let (mut table, name) = Table::of(&book, sheet, most)?;
    let date_system =
        if book.has_1904_epoch() { DateSystem::Date1904 } else { DateSystem::Date1900 };
    let options = FormatOptions { date_system, ..FormatOptions::default() };
    let mut cells = book.worksheet_cells_reader(&name)?;
    let look = |style: &Style| {
        let format = style.number_format.as_ref()?;
        let code = &format.format_code;
        // Excel shows these two dates as it is usual in the country of whoever looks at them.
        let is_ours = code == "General" || matches!(format.format_id, Some(14 | 22));
        (!is_ours).then(|| NumberFormat::parse(code).ok()).flatten()
    };
    let looks: Vec<_> = cells.styles().iter().map(look).collect();
    while let Some((cell, style)) = cells.next_cell_with_style_id()? {
        let look = looks.get(style).and_then(Option::as_ref);
        let (row, column) = cell.get_position();
        let value = cell.get_value();
        let number = match value {
            DataRef::Int(number) => Some(*number as f64),
            DataRef::Float(number) => Some(*number),
            DataRef::DateTime(moment) => Some(moment.as_f64()),
            _ => None,
        };
        let text = number.zip(look).and_then(|(it, look)| look.try_format(it, &options).ok());
        let text = text.unwrap_or_else(|| said(&Data::from(value.clone())));
        if !table.put(row as usize, column as usize, &text, number.is_some())? {
            break;
        }
    }
    Ok(table)
}

fn other<R: Read + Seek, B: Reader<R>>(mut book: B, sheet: usize, most: usize) -> Result<Table>
where
    B::Error: std::error::Error + 'static,
{
    let (mut table, name) = Table::of(&book, sheet, most)?;
    let range = book.worksheet_range(&name)?;
    let (top, left) = range.start().unwrap_or_default();
    for (row, column, value) in range.used_cells() {
        let is_number = value.is_float() || value.is_int() || value.is_datetime();
        if !table.put(top as usize + row, left as usize + column, &said(value), is_number)? {
            break;
        }
    }
    Ok(table)
}

/// As somebody would write it who knows nothing about how it should look.
fn said(value: &Data) -> String {
    match value {
        Data::Float(number) => general(*number),
        Data::DateTime(moment) if moment.is_duration() => {
            let seconds = (moment.as_f64() * 86_400.0).round();
            let (minutes, seconds) = ((seconds / 60.0).floor(), seconds % 60.0);
            format!("{}:{:02}:{seconds:02}", (minutes / 60.0).floor(), minutes % 60.0)
        }
        Data::DateTime(moment) => {
            let (year, month, day, hour, minute, second, _) = moment.to_ymd_hms_milli();
            let time = format!("{hour:02}:{minute:02}:{second:02}");
            let time = time.strip_suffix(":00").unwrap_or(&time);
            if moment.as_f64() < 1.0 {
                time.into()
            } else if time == "00:00" {
                format!("{year:04}-{month:02}-{day:02}")
            } else {
                format!("{year:04}-{month:02}-{day:02} {time}")
            }
        }
        Data::DateTimeIso(moment) => {
            moment.trim_end_matches("T00:00:00").trim_end_matches(":00").replace('T', " ")
        }
        Data::Bool(is) => if *is { "TRUE" } else { "FALSE" }.into(),
        Data::Empty => String::new(),
        _ => value.to_string(),
    }
}

/// 0.1 + 0.2 is 0.3 for everybody who looks at a table.
fn general(number: f64) -> String {
    let rounded: f64 = format!("{number:.14e}").parse().unwrap_or(number);
    if rounded != 0.0 && !(1e-9..1e15).contains(&rounded.abs()) {
        format!("{rounded:e}")
    } else {
        rounded.to_string()
    }
}

/// Values with something between them. The first lines show what that is.
fn plain(file: &mut dyn Input, rows: usize) -> Result<Table> {
    let mut bytes = Vec::new();
    // Whatever comes after so many letters is cut anyway.
    let most = LETTERS as u64 * 2;
    let read = again(file)?.take(most).read_to_end(&mut bytes)?;
    let mut table = Table::new(rows)?;
    let text = decoded(&bytes, (read as u64) < most);
    let mut text = text.trim_start_matches('\u{feff}');
    let mut between = None;
    // Excel understands this first line, and never shows it.
    if let Some(rest) = text.strip_prefix("sep=")
        && let Some((sign, rest)) = rest.split_once('\n')
    {
        (between, text) = (sign.bytes().next(), rest);
    }
    let between = between.unwrap_or_else(|| separator(text));
    let mut lines = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(between)
        .from_reader(text.as_bytes());
    let mut record = ByteRecord::new();
    let mut row = 0;
    let mut rest = text.as_bytes();
    'all: loop {
        // An empty line is a line too, so every value keeps its number.
        while let Some(after) = rest.strip_prefix(b"\n").or_else(|| rest.strip_prefix(b"\r\n")) {
            (rest, row) = (after, row + 1);
        }
        if !lines.read_byte_record(&mut record)? {
            break;
        }
        let end = usize::try_from(lines.position().byte()).unwrap_or(usize::MAX);
        let (done, after) = text.as_bytes().split_at_checked(end).unwrap_or_default();
        // It stops in the middle of an end of line from Windows.
        let half = if done.ends_with(b"\r") { after.strip_prefix(b"\n") } else { None };
        rest = half.unwrap_or(after);
        for (column, value) in record.iter().enumerate() {
            let value = String::from_utf8_lossy(value);
            let value = value.trim();
            if !table.put(row, column, value, is_number(value))? {
                break 'all;
            }
        }
        row += 1;
    }
    table.about.is_cut |= read as u64 == most;
    Ok(table)
}

/// What stands equally often in most of the first lines.
fn separator(text: &str) -> u8 {
    let score = |sign: u8| {
        let mut lines = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .delimiter(sign)
            .from_reader(text.as_bytes());
        let mut widths = HashMap::<usize, usize>::new();
        for line in lines.byte_records().take(50).map_while(std::result::Result::ok) {
            *widths.entry(line.len()).or_default() += 1;
        }
        widths
            .into_iter()
            .filter(|(width, _)| *width > 1)
            .map(|(width, lines)| (lines, width))
            .max()
    };
    // The first one wins if two are equal, and the comma is the usual one.
    let signs = *b"|\t;,";
    signs.into_iter().max_by_key(|sign| score(*sign)).unwrap_or(b',')
}

/// "1,234.50", "-3", "12 %" and "€ 5" are numbers for somebody who reads them.
fn is_number(text: &str) -> bool {
    let is_near = |sign: char| sign.is_whitespace() || "+-–.,'%()$€£¥".contains(sign);
    text.chars().any(|sign| sign.is_ascii_digit())
        && text.chars().all(|sign| sign.is_ascii_digit() || is_near(sign))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_people_write_them() {
        for (number, text) in [
            (0.1 + 0.2, "0.3"),
            (-3.0, "-3"),
            (1_234_567.0, "1234567"),
            (0.0, "0"),
            (1e20, "1e20"),
            (1.5e-12, "1.5e-12"),
        ] {
            assert_eq!(general(number), text);
        }
        for yes in ["1,234.50", "-3", "12 %", "€ 5", "(20)"] {
            assert!(is_number(yes), "{yes}");
        }
        for no in ["", "-", "B12", "2026-05-06T07:08", "one"] {
            assert!(!is_number(no), "{no}");
        }
    }

    #[test]
    fn what_stands_between_the_values() {
        assert_eq!(separator("a,b\n1,2\n"), b',');
        assert_eq!(separator("a;b\n1,5;2,5\n3,5;4\n"), b';');
        assert_eq!(separator("a\tb, c\n1\t2\n"), b'\t');
        assert_eq!(separator("\"a;b\",c\n\"1;2\",3\n"), b',');
        assert_eq!(separator("only words\n"), b',');
    }
}
