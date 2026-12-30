import Foundation

/// A file that is about to come. Big ones go in pieces, with the open protocol tus 1.0.0: the server keeps what
/// it has, so they go on after a break.
nonisolated struct Coming: Sendable {
    /// With the folders it is in.
    var path: String
    var bytes: Int
    var changedAt: Date?
    var ifExists: IfExists
}

nonisolated extension Api {
    /// Tells the server about it. All its bytes may come with the same question.
    func beginning(_ it: Coming, in folder: String) -> URLRequest {
        let about = [("path", it.path), ("ifExists", it.ifExists.rawValue), ("changedAt", it.changedAt?.formatted(.iso8601) ?? "")]
        var request = tus("folders/\(folder)/uploads", "POST")
        request.setValue("\(it.bytes)", forHTTPHeaderField: "Upload-Length")
        request.setValue(about.filter { !$1.isEmpty }.map { "\($0) \(Data($1.utf8).base64EncodedString())" }.joined(separator: ","), forHTTPHeaderField: "Upload-Metadata")
        return request
    }

    /// Where the bytes of it go from now on.
    @concurrent func begin(_ it: Coming, in folder: String) async throws -> String {
        let place = try await send(beginning(it, in: folder)).1.value(forHTTPHeaderField: "Location")
        guard let address = place?.split(separator: "/").last else { throw Trouble.strange }
        return String(address)
    }

    /// The next bytes, after so many that are there.
    func piece(of address: String, from: Int) -> URLRequest {
        var request = tus("uploads/\(address)", "PATCH")
        request.setValue("\(from)", forHTTPHeaderField: "Upload-Offset")
        return request
    }

    /// Sends a file while somebody waits for it, and gives the ID it has then. After a break it goes on where it
    /// was, also the next day: `remember` hears where that is.
    @concurrent func send(
        _ file: URL, _ it: Coming, to folder: String, goOnAt known: String?, _ tell: @escaping @MainActor @Sendable (Double) -> Void,
        remember: @Sendable (String) -> Void
    ) async throws -> String {
        if it.bytes < 8 << 20 {
            let (data, answer) = try await Self.session.upload(for: beginning(it, in: folder), fromFile: file, delegate: Listener(tell))
            guard let id = try Self.check(answer, data).value(forHTTPHeaderField: "Raff-File") else { throw Trouble.strange }
            return id
        }
        var (address, there, tries) = (known, 0, 0)
        while true {
            do {
                guard let place = address else {
                    let new = try await begin(it, in: folder)
                    (address, there) = (new, 0)
                    remember(new)
                    continue
                }
                let now: Progress = try await get("uploads/\(place)")
                if let id = now.file { return id }
                guard now.bytesTotal == it.bytes else { address = nil; continue }
                if now.bytesHere > there { (there, tries) = (now.bytesHere, 0) } else { there = now.bytesHere }
                // Small enough for every proxy in between.
                let count = min(64 << 20, it.bytes - there)
                let part = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
                defer { try? FileManager.default.removeItem(at: part) }
                try await writePart(of: file, from: there, count: count, to: part)
                let listener = Listener { [there] done in tell((Double(there) + done * Double(count)) / Double(it.bytes)) }
                let (data, answer) = try await Self.session.upload(for: piece(of: place, from: there), fromFile: part, delegate: listener)
                _ = try Self.check(answer, data)
            } catch Trouble.refused(let status, _) where [404, 410].contains(status) && address != nil && tries == 0 {
                (address, tries) = (nil, 1) // The server threw away what it had.
            } catch where !isCancelled(error) && (!isFinal(error) || statusOf(error) == 409 && address != nil) && tries < 5 {
                tries += 1
                try await Task.sleep(for: .seconds(tries))
            }
        }
    }

    private func tus(_ path: String, _ method: String) -> URLRequest {
        var request = request(at(path), method)
        request.setValue("1.0.0", forHTTPHeaderField: "Tus-Resumable")
        request.setValue("application/offset+octet-stream", forHTTPHeaderField: "Content-Type")
        return request
    }
}
