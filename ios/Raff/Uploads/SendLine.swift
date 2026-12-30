import UIKit

/// What is on its way in one piece: some small files together, or a part of a big one.
nonisolated struct Parcel: Codable, Sendable {
    var batch: Batch
    var ids: [Int64]
    var isBig = false
    /// A file that was only made for this, or nothing if it is one of theirs.
    var made: String?
    var bytes: Int
    /// So much of it left this device before it stopped.
    var sent: Int?
}

/// Hands files over to iOS, which sends them also while the app is closed. It wakes us when they are there.
nonisolated final class SendLine: NSObject, URLSessionDataDelegate, @unchecked Sendable {
    @MainActor var whenSeen: (() -> Void)?
    @MainActor var isBusy: () -> Bool = { false }
    @MainActor var onDone: ((Parcel, Result<(Data, HTTPURLResponse), any Error>) -> Void)?
    private let lock = NSLock()
    private var answers: [Int: Data] = [:]
    private var progress: [Int: Int] = [:]
    private var before = 0
    /// When something of it was sent last, as long as there is more to send.
    private var moved: [Int: Date] = [:]
    /// Until something of those moves that were there when the app opened again.
    private var woke: Date?

    /// Made at the first use, always on the main actor.
    @MainActor private(set) lazy var session: URLSession = {
        let how = URLSessionConfiguration.background(withIdentifier: "app.raffdrive.uploads")
        how.isDiscretionary = false
        how.sessionSendsLaunchEvents = true
        how.httpMaximumConnectionsPerHost = 4
        how.httpAdditionalHeaders = ["User-Agent": Api.agent]
        return URLSession(configuration: how, delegate: self, delegateQueue: nil)
    }()

    /// So many bytes left this device since the app started, and how many of them the server did not confirm yet.
    var sent: (all: Int, now: Int) {
        lock.withLock {
            let now = progress.values.reduce(0, +)
            return (before + now, now)
        }
    }

    @MainActor func start(_ request: URLRequest, _ file: URL, _ parcel: Parcel) {
        let task = session.uploadTask(with: request, fromFile: file)
        task.taskDescription = (try? JSONEncoder().encode(parcel)).map { String(decoding: $0, as: UTF8.self) }
        task.countOfBytesClientExpectsToSend = Int64(parcel.bytes)
        task.resume()
    }

    /// After a lost network iOS can wait a minute for a connection that is dead. If the server answers again,
    /// those begin anew, and the server says how much of them it has.
    @MainActor func endDead() async {
        let (dead, isStill) = lock.withLock {
            let limit = Date.now - 12
            let isStill = woke.map { $0 < limit } == true && !moved.values.contains { $0 >= limit }
            if isStill { woke = nil }
            return (moved.filter { $0.value < limit }.keys, isStill)
        }
        for task in dead.isEmpty && !isStill ? [] : await session.allTasks {
            let isOpen = task.countOfBytesSent == 0 || task.countOfBytesSent < task.countOfBytesExpectedToSend
            if dead.contains(task.taskIdentifier) || isStill && isOpen { task.cancel() }
        }
    }

    /// While the app was asleep or closed, nothing could say that it moved.
    @MainActor func wakeUp() {
        lock.withLock {
            moved = moved.mapValues { _ in .now }
            woke = .now
        }
    }

    @MainActor func count(_ batch: Batch) async -> Int { await session.allTasks.count { Self.parcel(of: $0)?.batch == batch } }

    @MainActor func end(_ batch: Batch) async {
        for task in await session.allTasks where Self.parcel(of: task)?.batch == batch { task.cancel() }
    }

    static func drop(_ parcel: Parcel) {
        if let made = parcel.made { try? FileManager.default.removeItem(at: Upload.outbox.appending(path: made)) }
    }

    static func parcel(of task: URLSessionTask) -> Parcel? {
        task.taskDescription.flatMap { try? JSONDecoder.plain.decode(Parcel.self, from: Data($0.utf8)) }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didSendBodyData: Int64, totalBytesSent: Int64, totalBytesExpectedToSend: Int64) {
        // The last bit is for the server, until it says that everything is saved.
        let before = lock.withLock {
            defer {
                progress[task.taskIdentifier] = Int(totalBytesSent) * 95 / 100
                moved[task.taskIdentifier] = totalBytesSent < totalBytesExpectedToSend ? .now : nil
            }
            return progress[task.taskIdentifier] ?? 0
        }
        // iOS sends it again from the start, but the server may have most of it. We ask, and go on from there.
        if Int(totalBytesSent) < before, Self.parcel(of: task)?.isBig == true { task.cancel() }
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        lock.withLock { answers[dataTask.taskIdentifier, default: Data()].append(data) }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: (any Error)?) {
        let (data, sent) = lock.withLock {
            let sent = progress.removeValue(forKey: task.taskIdentifier) ?? 0
            before += sent
            moved[task.taskIdentifier] = nil
            return (answers.removeValue(forKey: task.taskIdentifier) ?? Data(), sent)
        }
        guard var parcel = Self.parcel(of: task) else { return }
        parcel.sent = sent
        Self.drop(parcel)
        let result = Result { () throws -> (Data, HTTPURLResponse) in
            if let error { throw error }
            return (data, try Api.check(task.response, data))
        }
        Task { @MainActor in self.onDone?(parcel, result) }
    }

    /// What came of it is written down first, and the next ones are on their way. After that iOS stops us, and
    /// half a minute is all it gives.
    @MainActor func settle() async {
        for _ in 0..<40 {
            try? await Task.sleep(for: .milliseconds(500))
            if !isBusy() { break }
        }
    }

    func urlSessionDidFinishEvents(forBackgroundURLSession session: URLSession) {
        Task { @MainActor in
            await self.settle()
            self.whenSeen?()
            self.whenSeen = nil
        }
    }
}

/// This one cannot be read any more.
nonisolated struct LostFile: Error { var id: Int64? }

/// Many small files in one question, as a form. It lies on the disk, because iOS sends only what lies there.
@concurrent nonisolated func writeForm(_ some: [Upload], to file: URL, border: String) async throws {
    let list = some.map { NewFile(changedAt: $0.changedAt?.formatted(.iso8601), ifExists: $0.ifExists, path: $0.path) }
    FileManager.default.createFile(atPath: file.path(percentEncoded: false), contents: nil)
    let out = try FileHandle(forWritingTo: file)
    defer { try? out.close() }
    func say(_ text: String) throws { try out.write(contentsOf: Data(text.utf8)) }
    do {
        try say("--\(border)\r\nContent-Disposition: form-data; name=\"files\"\r\n\r\n")
        try out.write(contentsOf: JSONEncoder().encode(list))
        for upload in some {
            guard let bytes = try? Data(contentsOf: upload.url), bytes.count == upload.bytes else { throw LostFile(id: upload.id) }
            try say("\r\n--\(border)\r\nContent-Disposition: form-data; name=\"file\"; filename=\"file\"\r\nContent-Type: application/octet-stream\r\n\r\n")
            try out.write(contentsOf: bytes)
        }
        try say("\r\n--\(border)--\r\n")
    } catch {
        try? FileManager.default.removeItem(at: file)
        throw error
    }
}

/// Whoever leaves the app a moment later still gets their files up: iOS lets it go on for about half a minute.
final class Grace {
    private var id = UIBackgroundTaskIdentifier.invalid
    init() { id = UIApplication.shared.beginBackgroundTask { [weak self] in self?.end() } }
    func end() {
        if id != .invalid { UIApplication.shared.endBackgroundTask(id) }
        id = .invalid
    }
}
