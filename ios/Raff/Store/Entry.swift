import Foundation
import GRDB

/// A file or a folder, as the server described it last.
nonisolated struct Entry: Codable, Hashable, Sendable, Identifiable, FetchableRecord, PersistableRecord {
    static let databaseTableName = "items"
    static let persistenceConflictPolicy = PersistenceConflictPolicy(insert: .replace, update: .replace)

    var id: String
    var name: String
    /// Its place in a list by name, so nothing has to be sorted while somebody waits.
    var place: String
    var isFolder: Bool
    /// Nothing if this person may not open the folder it is in.
    var folder: String?
    var drive: String
    var level: Level
    var bytes: Int
    var changedAt: Date
    var changedBy: String?
    var version: String?
    var kind: FileKind?
    var scan: Scan?
    var hasSmall: Bool
    var hasLarge: Bool
    var hasLink: Bool
    var isStarred: Bool
    var sharedWith: Int
    /// The IDs of the tags that this person gave to it, with a space between them.
    var tags: String

    static func databaseDateEncodingStrategy(for column: String) -> DatabaseDateEncodingStrategy { .timeIntervalSince1970 }
    static func databaseDateDecodingStrategy(for column: String) -> DatabaseDateDecodingStrategy { .timeIntervalSince1970 }

    var tagIds: [String] { tags.split(separator: " ").map(String.init) }

    init(_ it: Item, folder: String?, drive: String, level: Level) {
        self.init(
            id: it.id, name: it.name, place: placeOf(it.name), isFolder: it.isFolder, folder: folder, drive: drive,
            level: level, bytes: it.bytes, changedAt: date(it.changedAt), changedBy: it.changedBy, version: it.version,
            kind: it.fileKind, scan: it.scan, hasSmall: it.hasSmall, hasLarge: it.hasLarge, hasLink: it.hasLink,
            isStarred: it.isStarred, sharedWith: it.sharedWith, tags: it.tags.joined(separator: " "))
    }

    init(_ it: Found) {
        self.init(
            id: it.id, name: it.name, place: placeOf(it.name), isFolder: it.isFolder, folder: it.folder?.id, drive: it.drive,
            level: it.level, bytes: it.bytes, changedAt: date(it.changedAt), changedBy: it.changedBy, version: it.version,
            kind: it.fileKind, scan: it.scan, hasSmall: it.hasSmall, hasLarge: it.hasLarge, hasLink: it.hasLink,
            isStarred: it.isStarred, sharedWith: it.sharedWith, tags: it.tags.joined(separator: " "))
    }

    init(_ it: FoundInside) {
        self.init(
            id: it.id, name: it.name, place: placeOf(it.name), isFolder: it.isFolder, folder: it.folder?.id, drive: it.drive,
            level: it.level, bytes: it.bytes, changedAt: date(it.changedAt), changedBy: it.changedBy, version: it.version,
            kind: it.fileKind, scan: it.scan, hasSmall: it.hasSmall, hasLarge: it.hasLarge, hasLink: it.hasLink,
            isStarred: it.isStarred, sharedWith: it.sharedWith, tags: it.tags.joined(separator: " "))
    }

    init(
        id: String, name: String, place: String, isFolder: Bool, folder: String?, drive: String, level: Level, bytes: Int,
        changedAt: Date, changedBy: String?, version: String?, kind: FileKind?, scan: Scan?, hasSmall: Bool, hasLarge: Bool,
        hasLink: Bool, isStarred: Bool, sharedWith: Int, tags: String
    ) {
        (self.id, self.name, self.place, self.isFolder, self.folder) = (id, name, place, isFolder, folder)
        (self.drive, self.level, self.bytes, self.changedAt) = (drive, level, bytes, changedAt)
        (self.changedBy, self.version, self.kind, self.scan) = (changedBy, version, kind, scan)
        (self.hasSmall, self.hasLarge, self.hasLink, self.isStarred) = (hasSmall, hasLarge, hasLink, isStarred)
        (self.sharedWith, self.tags) = (sharedWith, tags)
    }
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

/// A folder whose content this device knows, or one of the lists of `Listed`.
nonisolated struct KnownFolder: Codable, Sendable, FetchableRecord, PersistableRecord {
    static let databaseTableName = "known"
    static let persistenceConflictPolicy = PersistenceConflictPolicy(insert: .replace, update: .replace)
    var id: String
    var level: Level
    /// Not only the first part of it.
    var isWhole: Bool
    /// When the server said it, in seconds. 0 means that it has to say it again.
    var askedAt: Double
}

/// What a list says about one of its lines. In a folder there is nothing more to say than the file itself.
nonisolated struct Listed: Codable, Hashable, Sendable, FetchableRecord, PersistableRecord {
    static let databaseTableName = "lists"
    var list: String
    var position: Int
    var item: String
    var folderName: String?
    var sharedBy: String?
    var openedAt: Date?
    var hasPassword: Bool
    var expiresAt: Date?
    /// How often somebody opened a public link.
    var opened: Int

    static func databaseDateEncodingStrategy(for column: String) -> DatabaseDateEncodingStrategy { .timeIntervalSince1970 }
    static func databaseDateDecodingStrategy(for column: String) -> DatabaseDateDecodingStrategy { .timeIntervalSince1970 }
}

nonisolated struct Line: Hashable, Sendable, Identifiable {
    var item: Entry
    var listed: Listed?
    var id: String { item.id }
}

/// A text that sorts like the name: "File 9" before "File 10", and "émile" next to "Emile".
nonisolated func placeOf(_ name: String) -> String {
    let plain = name.folding(options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive], locale: nil)
    var key = ""
    var digits = ""
    func end() {
        if digits.isEmpty { return }
        let number = digits.drop { $0 == "0" }
        // Longer numbers are larger, so first comes how long it is.
        key += "0\(UnicodeScalar(UInt8(min(number.count, 60)) + 48))\(number)"
        digits = ""
    }
    for letter in plain {
        if letter.isASCII, letter.isNumber { digits.append(letter) } else { end(); key.append(letter) }
    }
    end()
    return key + "\u{1}" + name
}
