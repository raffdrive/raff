import Foundation

/// What somebody gave to Raff in the share menu of another app. The program behind that menu is closed a moment
/// later, so it only writes this down and lets iOS send it. When Raff is awake again, it looks what became of it.
nonisolated struct Handed: Codable, Sendable {
    struct File: Codable, Sendable {
        /// Its name beside this list, and the one that it gets.
        var file, path: String
        var bytes: Int
        var changedAt: Date?
        /// Where the bytes of a big one go, once the server said it.
        var address: String?
        var coming: Coming { Coming(path: path, bytes: bytes, changedAt: changedAt, ifExists: .keepBoth) }
    }
    /// Who gave them.
    var account: String
    var folder: String
    var files: [File]

    static let inbox = Common.folder.appending(path: "handed")
    static let big = 8 << 20
    private static let list = "list.json"

    /// Written last, so whoever finds it finds everything.
    func save(in home: URL) throws { try JSONEncoder().encode(self).write(to: home.appending(path: Self.list), options: .atomic) }

    init(account: String, folder: String, files: [File]) { (self.account, self.folder, self.files) = (account, folder, files) }

    init?(in home: URL) {
        guard let data = try? Data(contentsOf: home.appending(path: Self.list)), let list = try? JSONDecoder.plain.decode(Handed.self, from: data) else { return nil }
        self = list
    }

    static var homes: [URL] { (try? FileManager.default.contentsOfDirectory(at: inbox, includingPropertiesForKeys: [.creationDateKey])) ?? [] }

    /// So many may not be on the server yet.
    static var waiting: Int { homes.map { home in Handed(in: home)?.files.count { hasArrived($0, in: home) != true } ?? 0 }.reduce(0, +) }

    @MainActor private static var lines: [URL: URLSession] = [:]

    /// The line on which iOS sends them, while nobody of us is awake. There can only be one of each.
    @MainActor static func line(of home: URL) -> URLSession {
        if let line = lines[home] { return line }
        let how = URLSessionConfiguration.background(withIdentifier: name + home.lastPathComponent)
        how.sharedContainerIdentifier = Common.group
        how.sessionSendsLaunchEvents = true
        how.isDiscretionary = false
        how.httpAdditionalHeaders = ["User-Agent": Api.agent]
        let line = URLSession(configuration: how, delegate: Arrivals(home), delegateQueue: nil)
        lines[home] = line
        return line
    }

    /// What became of a file, if iOS said it already.
    static func hasArrived(_ file: File, in home: URL) -> Bool? {
        guard let word = try? String(contentsOf: home.appending(path: file.file + Arrivals.ending), encoding: .utf8) else { return nil }
        return word == Arrivals.yes
    }

    static let name = "app.raffdrive.handed."

    @MainActor static func stop(_ home: URL) {
        line(of: home).invalidateAndCancel()
        lines[home] = nil
    }

    @MainActor static func forget(_ home: URL) {
        stop(home)
        try? FileManager.default.removeItem(at: home)
    }

    @MainActor static func forgetAll() { homes.forEach(forget) }
}

/// iOS says only once what became of a file, to whoever of us is awake. So it is written down beside it.
private nonisolated final class Arrivals: NSObject, URLSessionTaskDelegate {
    static let (ending, yes) = (".sent", "yes")
    private let home: URL
    init(_ home: URL) { self.home = home }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: (any Error)?) {
        guard let file = task.taskDescription else { return }
        let status = (task.response as? HTTPURLResponse)?.statusCode ?? 0
        let word = error == nil && (200..<300).contains(status) ? Self.yes : "no"
        try? word.write(to: home.appending(path: file + Self.ending), atomically: true, encoding: .utf8)
    }
}
