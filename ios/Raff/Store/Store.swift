import Foundation
import GRDB

/// What this device remembers. Everything the screens show comes from here, so it is there at once. Uploads
/// that wait are in here too, so a new table always needs a new step at the end, and no step ever changes.
/// No table is "without rowid": SQLite never tells when one of those changes, and the screens would stay old.
nonisolated struct Store: Sendable {
    let base: DatabasePool

    init(at folder: URL) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        base = try DatabasePool(path: folder.appending(path: "raff.sqlite").path(percentEncoded: false))
        var steps = DatabaseMigrator()
        steps.registerMigration("1") { db in
            try db.execute(sql: """
                create table settings (key text primary key, value text not null);
                create table items (
                    id text primary key, name text not null, place text not null, isFolder bool not null,
                    folder text, drive text not null, level text not null, bytes integer not null,
                    changedAt double not null, changedBy text, version text, kind text, scan text,
                    hasSmall bool not null, hasLarge bool not null, hasLink bool not null,
                    isStarred bool not null, sharedWith integer not null, tags text not null
                );
                create index items_in_folder on items (folder, isFolder desc, place);
                create table known (id text primary key, level text not null, isWhole bool not null, askedAt double not null);
                create table lists (
                    list text not null, position integer not null, item text not null, folderName text, sharedBy text,
                    openedAt double, hasPassword bool not null, expiresAt double, opened integer not null,
                    primary key (list, position)
                );
                create table uploads (
                    id integer primary key autoincrement, batch text not null, file text not null, folder text not null,
                    path text not null, isFolder bool not null, bytes integer not null, changedAt double,
                    ifExists text not null, step text not null, address text, arrived integer not null, why text,
                    photo text
                );
                create index uploads_by_step on uploads (batch, step);
                create table photos (id text primary key, changedAt double not null);
                create table kept (id text primary key);
                """)
        }
        try steps.migrate(base)
    }

    func setting<T: Decodable>(_ type: T.Type, _ key: String) -> T? {
        let text = try? base.read { try String.fetchOne($0, sql: "select value from settings where key = ?", arguments: [key]) }
        return text.flatMap { try? JSONDecoder.plain.decode(T.self, from: Data($0.utf8)) }
    }

    func set(_ key: String, _ value: (some Encodable)?) {
        let text = value.flatMap { try? JSONEncoder().encode($0) }.map { String(decoding: $0, as: UTF8.self) }
        try? base.write { try Self.set($0, key, text) }
    }

    static func set(_ db: Database, _ key: String, _ text: String?) throws {
        if let text {
            try db.execute(sql: "insert or replace into settings values (?, ?)", arguments: [key, text])
        } else {
            try db.execute(sql: "delete from settings where key = ?", arguments: [key])
        }
    }

    /// Somebody logged out. The next person must not see any of this.
    func forgetAll() async {
        try? await base.write { db in
            for table in ["items", "known", "lists", "uploads", "photos", "kept"] { try db.execute(sql: "delete from \(table)") }
            // How the app looks belongs to the device.
            try db.execute(sql: "delete from settings where key not in ('account', 'choices')")
        }
    }
}
