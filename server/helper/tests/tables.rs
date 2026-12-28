//! Tables, from the real program.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::process::Command;

use flate2::read::GzDecoder;
use serde_json::{Value, json};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn table(file: &File, sheet: usize) -> Option<Value> {
    begin_of(file, sheet, usize::MAX)
}

fn begin_of(mut file: &File, sheet: usize, most: usize) -> Option<Value> {
    file.rewind().unwrap();
    let mut helper = Command::new(env!("CARGO_BIN_EXE_raff-helper"));
    let helper = helper.args(["table", "400", &sheet.to_string(), &most.to_string()]);
    let answer = helper.stdin(file.try_clone().unwrap()).output().unwrap();
    let mut text = String::new();
    GzDecoder::new(&*answer.stdout).read_to_string(&mut text).ok()?;
    answer.status.success().then(|| serde_json::from_str(&text).unwrap())
}

fn text(content: impl AsRef<[u8]>) -> File {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(content.as_ref()).unwrap();
    file
}

/// The least that is an Excel file: two sheets, a hidden one, and these ways to show a number.
fn excel(lines: &str) -> File {
    let mut zip = ZipWriter::new(tempfile::tempfile().unwrap());
    let sheet = |name: &str, id: u32, more: &str| {
        format!(r#"<sheet name="{name}" sheetId="{id}" {more} r:id="rId{id}"/>"#)
    };
    let sheets =
        sheet("Costs", 1, "") + &sheet("Secret", 2, r#"state="hidden""#) + &sheet("رحلة", 3, "");
    let rels: String = (1..=3)
        .map(|id| {
            let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
            format!(
                r#"<Relationship Id="rId{id}" Type="{kind}/worksheet" Target="worksheets/sheet{id}.xml"/>"#
            )
        })
        .collect();
    let main = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;
    let r = r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let package = r#"xmlns="http://schemas.openxmlformats.org/package/2006/relationships""#;
    let one = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>one</t></is></c></row>"#;
    let mut add = |name: &str, content: String| {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    };
    let office =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    let book = format!(r#"<Relationship Id="rId1" Type="{office}" Target="xl/workbook.xml"/>"#);
    add("_rels/.rels", format!("<Relationships {package}>{book}</Relationships>"));
    add("xl/workbook.xml", format!("<workbook {main} {r}><sheets>{sheets}</sheets></workbook>"));
    add("xl/_rels/workbook.xml.rels", format!("<Relationships {package}>{rels}</Relationships>"));
    add(
        "xl/styles.xml",
        format!(
            r##"<styleSheet {main}><numFmts count="1"><numFmt numFmtId="164" formatCode="&quot;€&quot; #,##0.00"/></numFmts>
            <cellXfs count="4"><xf numFmtId="0"/><xf numFmtId="164" applyNumberFormat="1"/><xf numFmtId="9" applyNumberFormat="1"/><xf numFmtId="14" applyNumberFormat="1"/></cellXfs></styleSheet>"##
        ),
    );
    for (id, lines) in [(1, lines), (2, one), (3, one)] {
        let sheet = format!("<worksheet {main}><sheetData>{lines}</sheetData></worksheet>");
        add(&format!("xl/worksheets/sheet{id}.xml"), sheet);
    }
    zip.finish().unwrap()
}

#[test]
fn excel_shows_numbers_as_they_are_meant() {
    let file = excel(
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>What</t></is></c><c r="B1" t="inlineStr"><is><t>Cost</t></is></c><c r="C1" t="inlineStr"><is><t>Paid</t></is></c><c r="D1" t="inlineStr"><is><t>Day</t></is></c></row>
        <row r="2"><c r="A2" t="inlineStr"><is><t>Boat</t></is></c><c r="B2" s="1"><v>1234.5</v></c><c r="C2" s="2"><v>0.25</v></c><c r="D2" s="3"><v>46031</v></c></row>
        <row r="4"><c r="B4"><v>0.30000000000000004</v></c><c r="C4" t="b"><v>1</v></c></row>"#,
    );
    let costs = table(&file, 0).unwrap();
    assert_eq!(costs["sheets"], json!(["Costs", "رحلة"]), "nobody sees the hidden one");
    assert_eq!(
        costs["rows"],
        json!([
            ["What", "Cost", "Paid", "Day"],
            ["Boat", "€ 1,234.50", "25%", "2026-01-09"],
            [],
            ["", "0.3", "TRUE"]
        ])
    );
    assert_eq!((&costs["hasHead"], &costs["isCut"]), (&json!(true), &json!(false)));
    assert_eq!(costs["columns"][1], json!({ "width": 10, "isNumber": true }));
    assert_eq!(costs["columns"][0]["isNumber"], false);
    let second = table(&file, 1).unwrap();
    assert_eq!((&second["rows"], &second["sheet"]), (&json!([["one"]]), &json!(1)));
    assert_eq!(table(&file, 2), None);
}

#[test]
fn from_before_2007() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/files/old.xls");
    let old = table(&File::open(path).unwrap(), 0).unwrap();
    assert!(!old["rows"].as_array().unwrap().is_empty(), "{old}");
}

#[test]
fn values_with_something_between_them() {
    let rows = |content: &[u8]| table(&text(content), 0).unwrap()["rows"].take();
    let expected = json!([["Name", "Age"], ["Ida", "31"], ["Max; or Moritz", "5"]]);
    assert_eq!(rows(b"Name,Age\r\nIda,31\r\nMax; or Moritz,5\r\n"), expected);
    assert_eq!(rows(b"sep=;\r\nName;Age\nIda;31\n\"Max; or Moritz\";5"), expected);
    assert_eq!(rows(b"\xef\xbb\xbfName\tAge\nIda\t31\nMax; or Moritz\t5\n"), expected);
    // A value can have several lines, and Windows has its own alphabet.
    assert_eq!(rows(b"a,b\n\"1\n2\",M\xfcller\n"), json!([["a", "b"], ["1\n2", "Müller"]]));
    // An empty line is a line too.
    for end in ["\n", "\r\n"] {
        let text = ["", "a", "", "", "\"b\n\nc\"", "d", ""].join(end);
        assert_eq!(rows(text.as_bytes()), json!([[], ["a"], [], [], ["b\n\nc"], ["d"]]));
    }
    assert_eq!(rows("الاسم,العمر\nليلى,30\n".as_bytes())[1], json!(["ليلى", "30"]));
}

#[test]
fn a_big_table_is_quick_and_a_bigger_one_is_cut() {
    let mut lines = String::from("Number,Name,Place,Cost\n");
    for number in 1..=200_100 {
        writeln!(lines, "{number},Person {number},Oslo,{number}.50").unwrap();
    }
    let begin = std::time::Instant::now();
    let file = text(lines);
    let big = table(&file, 0).unwrap();
    assert!(begin.elapsed().as_secs() < 15, "{:?}", begin.elapsed());
    let rows = big["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &big["isCut"]), (200_000, &json!(true)));
    assert_eq!(rows[199_999][0], "199999");
    let phone = begin_of(&file, 0, 1000).unwrap();
    assert_eq!((phone["rows"].as_array().unwrap().len(), &phone["isCut"]), (1000, &json!(true)));
}

#[test]
fn tricks_end_quickly() {
    // Two values as far from each other as Excel can put them.
    let far = excel(
        r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="1048576"><c r="XFD1048576"><v>2</v></c></row>"#,
    );
    let far = table(&far, 0).unwrap();
    assert_eq!((&far["rows"], &far["isCut"]), (&json!([["1"]]), &json!(true)));
    let full = r#"<row><c r="XFD1"><v>2</v></c></row>"#;
    let wide: String = (1..=5000).map(|row| full.replace("XFD1", &format!("XFD{row}"))).collect();
    let wide = table(&excel(&wide), 0).unwrap();
    assert_eq!(wide["isCut"], true);
    for nothing in [text("%PDF-1.7"), text([0, 1, 2]), excel("<row")] {
        assert_eq!(table(&nothing, 0), None);
    }
}
