import Foundation
import UniformTypeIdentifiers

/// Decides the icon of a file and how it opens. The same as `kinds.ts` on the website.
nonisolated enum Kind: String, Sendable {
    case pdf, doc, sheet, picture, video, sound, text, zip, other
}

private nonisolated let endings: [Kind: Set<String>] = [
    .pdf: "pdf",
    .doc: "doc docx docm odt rtf pages ppt pptx pptm odp key epub",
    .sheet: "xls xlsx xlsm xlsb ods csv tsv numbers",
    .picture: "jpg jpeg png gif webp avif svg bmp ico heic heif tif tiff raw dng cr2 nef arw psd",
    .video: "mp4 m4v mov webm mkv avi divx wmv mpg mpeg vob m2ts mts 3gp 3g2 flv f4v mxf ogv",
    .sound: "mp3 m4a aac wav flac ogg opus oga wma mka ac3 dts amr aif aiff caf ape wv",
    .text: "txt md markdown log json xml yml yaml toml ini conf env sh bat ps1 sql html htm css js mjs ts tsx jsx "
        + "svelte vue py rb rs go java kt swift c h cpp hpp cs php lua srt vtt",
    .zip: "zip cbz tar gz tgz bz2 xz zst 7z rar iso dmg apk jar deb rpm",
].mapValues { Set($0.split(separator: " ").map(String.init)) }

private nonisolated let kinds = Dictionary(uniqueKeysWithValues: endings.flatMap { kind, all in all.map { ($0, kind) } })

/// With these endings, the name says it better than the bytes: a table can be only text or a zip.
private nonisolated let better: [Kind: Set<String>] = [
    .text: ["csv", "tsv", "svg", "rtf"],
    .zip: endings[.doc, default: []].union(endings[.sheet, default: []]),
    .doc: endings[.sheet, default: []],
    .video: endings[.sound, default: []],
    .sound: endings[.video, default: []],
]

nonisolated func endingOf(_ name: String) -> String { split(name).ending.dropFirst().lowercased() }

/// "Boat.JPG" is "Boat" and ".JPG". What begins with a dot has no ending.
nonisolated func split(_ name: String) -> (name: String, ending: String) {
    guard let dot = name.lastIndex(of: "."), dot > name.startIndex, name.distance(from: dot, to: name.endIndex) <= 10 else {
        return (name, "")
    }
    return (String(name[..<dot]), String(name[dot...]))
}

nonisolated func kindOf(_ name: String, _ fileKind: FileKind?) -> Kind {
    let inside = fileKind.flatMap { Kind(rawValue: $0.rawValue) }
    let ending = endingOf(name)
    if let inside, better[inside]?.contains(ending) != true { return inside }
    return kinds[ending] ?? inside ?? .other
}

nonisolated extension Entry {
    var what: Kind { kindOf(name, kind) }

    /// As small as an icon, a page is only white.
    var isPage: Bool { [.pdf, .doc, .sheet].contains(what) }

    /// Something that can be read, and so be about the same as another one.
    var hasWords: Bool { !isFolder && (isPage || what == .text) }

    /// What can be opened like a folder. The other kinds of archives cannot.
    var isZip: Bool {
        let closed: Set = ["tar", "gz", "tgz", "bz2", "xz", "zst", "7z", "rar", "iso", "dmg", "deb", "rpm"]
        return !isFolder && what == .zip && !closed.contains(endingOf(name))
    }

    var isMarkdown: Bool { ["md", "markdown", "mdx"].contains(endingOf(name)) }

    /// What the iPhone can draw itself, so the file is as good as a picture of it.
    var isDrawn: Bool {
        what == .picture && ["jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "heif", "tif", "tiff", "avif"].contains(endingOf(name))
    }

    /// What the iPhone can play itself.
    var isPlayed: Bool {
        ["mp4", "m4v", "mov", "3gp", "3g2", "mp3", "m4a", "aac", "wav", "flac", "aif", "aiff", "caf", "ac3", "amr"]
            .contains(endingOf(name))
    }
}
