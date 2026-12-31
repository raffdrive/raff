import Foundation
import GRDB

/// Photos that go by themselves have a line of their own, and wait for Wi-Fi if somebody wants that.
nonisolated enum Batch: String, Codable, Sendable { case mine, photos }

nonisolated enum Step: String, Codable, Sendable, DatabaseValueConvertible {
    /// Nobody asked the server yet whether it has this file already.
    case new
    /// Another file has its name. Somebody has to say what happens.
    case asked
    case ready, sending, done
    /// The server had it already, going by its size and date.
    case same
    case skipped, failed
}

/// A file on this device, and where it goes. It stays in here until it is there, whatever happens.
nonisolated struct Upload: Codable, Equatable, Sendable, Identifiable, FetchableRecord, MutablePersistableRecord {
    static let databaseTableName = "uploads"
    var id: Int64?
    var batch: Batch
    /// Where our own copy lies, below the folder for what goes out. Nothing for a folder.
    var file: String
    /// The ID of the folder they go to.
    var folder: String
    /// With the folders it is in: `Trip/Day 1/boat.jpg`.
    var path: String
    var isFolder = false
    var bytes = 0
    var changedAt: Date?
    var ifExists = IfExists.newVersion
    var step = Step.new
    /// Where the bytes of a big one go, once the server said it.
    var address: String?
    /// So many bytes of a big one are there for sure.
    var arrived = 0
    /// Why it did not work.
    var why: String?
    /// The photo on this iPhone that it was made from.
    var photo: String?

    var name: String { path.split(separator: "/").last.map(String.init) ?? path }

    static func databaseDateEncodingStrategy(for column: String) -> DatabaseDateEncodingStrategy { .timeIntervalSince1970 }
    static func databaseDateDecodingStrategy(for column: String) -> DatabaseDateDecodingStrategy { .timeIntervalSince1970 }
    mutating func didInsert(_ inserted: InsertionSuccess) { id = inserted.rowID }

    /// iOS closes the app when it wants to, and the file must still be there for the next try. So everything
    /// that goes is first copied to here. On the same disk, a copy takes no room and no time.
    static let outbox = URL.applicationSupportDirectory.appending(path: "outbox")
    var url: URL { Self.outbox.appending(path: file) }
}

/// What there is to say about files that are on their way.
struct Going: Equatable {
    var all = 0, done = 0, same = 0, skipped = 0, failed = 0
    /// These have the name of something that is there. Somebody has to say what happens.
    var taken = 0
    var takenNames: [String] = []
    /// So many folders are there now.
    var folders = 0
    var bytes = 0, arrived = 0
    /// One file has a name, and that says more than "0 of 1".
    var name: String?
    /// Bytes in a second.
    var speed: Double?
    var secondsLeft: Double?
    /// So many files were found, and there may be more.
    var reading: Int?
    /// The folders that somebody chose for them, as long as the app is open.
    var to: Set<String> = []
    var isPaused = false
    /// The server does not answer. It goes on by itself.
    var isWaiting = false

    var isShown: Bool { all + folders > 0 || reading != nil }
    var finished: Int { done + same + skipped + failed }
    /// Everything is done, and only the last sentence is still there.
    var isOver: Bool { isShown && reading == nil && finished >= all }

    /// All of them are where they should be, and there is nothing else to say.
    var isWhole: Bool { isOver && failed + same + skipped == 0 }

    /// From 0 to 1. How long it takes goes by the bytes, and a little for every file, however small.
    var part: Double {
        let cost = bytes + (all - failed) * Self.perFile
        return cost <= 0 ? 1 : min(max(Double(arrived + (finished - failed) * Self.perFile) / Double(cost), 0), 1)
    }
    static let perFile = 20_000

    var title: String {
        if let reading { return t("upload_reading", reading) }
        if !isOver { return t("upload_now", done + same + skipped, all) }
        if done > 0 { return t("upload_done", done) }
        if folders > 0, all == 0 { return t("upload_folders", folders) }
        return t(same > 0 ? "upload_nothing" : "upload_none")
    }

    /// How much, how fast and how long, or why it stands still.
    var more: String {
        let size = t("upload_size", Words.size(arrived), Words.size(bytes))
        var parts: [String]
        if isOver {
            parts = [(1..<max(all, 2)).contains(same) && same < all ? t("upload_same", same) : nil, skipped > 0 ? t("upload_skipped", skipped) : nil].compactMap { $0 }
        } else if reading != nil {
            parts = []
        } else if isPaused {
            parts = [t("upload_paused"), size]
        } else if isWaiting {
            parts = [t("upload_offline")]
        } else {
            parts = [secondsLeft.map { t("upload_left", Words.roughly($0)) }, size, speed.flatMap { $0 < 1 ? nil : t("upload_speed", Words.size(Int($0))) }].compactMap { $0 }
        }
        return parts.joined(separator: ", ")
    }
}

/// Finds out how fast it is and how long it still takes. Somebody has to ask it once a second.
struct Meter {
    private var moved = 0, finished = 0, seconds = -1
    private var speed = 0.0, perSecond = 0.0

    mutating func look(_ now: Going, _ moved: Int) -> (speed: Double?, left: Double?) {
        let bytes = max(0, moved - self.moved)
        let files = max(0, now.finished - finished)
        (self.moved, finished) = (moved, now.finished)
        seconds += 1
        // The first second says nothing about the connection yet.
        if seconds == 0 { return (nil, nil) }
        let weight = 1 / Double(min(seconds, 10))
        speed += (Double(bytes) - speed) * weight
        perSecond += (Double(bytes + files * Going.perFile) - perSecond) * weight
        if seconds < 3 { return (nil, nil) }
        let left = Double(now.bytes - now.arrived + (now.all - now.finished) * Going.perFile)
        let time = perSecond > 0 ? left / perSecond : .infinity
        return (speed, time < 100 * 3600 ? time : nil)
    }
}
