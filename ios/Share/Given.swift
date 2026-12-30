import Observation
import UIKit
import UniformTypeIdentifiers

/// The files that another app gives us. They are gone when that app closes, so each is copied first.
@Observable final class Given {
    struct One: Identifiable {
        let id: Int
        /// What the other app calls it, if it says so.
        let name: String?
        /// Nothing as long as it is on its way.
        var file: Handed.File?
        var isLost = false
    }
    private(set) var all: [One]
    @ObservationIgnored private let home = Handed.inbox.appending(path: UUID().uuidString)
    @ObservationIgnored private var reading: Task<Void, Never>?

    init(_ everything: [NSItemProvider]) {
        // Some apps add a text or a link to their files.
        let given = everything.filter(\.isFile)
        all = given.enumerated().map { One(id: $0, name: $1.suggestedName) }
        reading = Task {
            for (index, one) in given.enumerated() {
                do { all[index].file = try await copy(one, "\(index)") } catch { all[index].isLost = true }
            }
        }
    }

    var isEmpty: Bool { all.allSatisfy(\.isLost) }
    var lost: Int { all.count(where: \.isLost) }

    func isRead() async { await reading?.value }

    /// Gives all of them to iOS, which sends them also when we are closed. Without a network it waits for one.
    func send(to folder: String) async throws {
        let api = try Common.api()
        guard let account = Common.account else { throw Trouble.notLoggedIn }
        var list = Handed(account: account.id, folder: folder, files: all.compactMap(\.file))
        // With an address, a break in the middle of a big one costs nothing.
        for index in list.files.indices where list.files[index].bytes >= Handed.big {
            do { list.files[index].address = try await api.begin(list.files[index].coming, in: folder) } catch let trouble as Trouble {
                if trouble.isFinal { throw trouble }
            } catch { break } // Without a network it would only take long.
        }
        try list.save(in: home)
        let line = Handed.line(of: home)
        for one in list.files {
            let request = one.address.map { api.patient(minutes: 5).piece(of: $0, from: 0) } ?? api.patient(minutes: 5).beginning(one.coming, in: folder)
            let task = line.uploadTask(with: request, fromFile: home.appending(path: one.file))
            task.taskDescription = one.file
            task.countOfBytesClientExpectsToSend = Int64(one.bytes)
            task.resume()
        }
    }

    /// Somebody changed their mind.
    func forget() {
        reading?.cancel()
        try? FileManager.default.removeItem(at: home)
    }

    private func copy(_ one: NSItemProvider, _ name: String) async throws -> Handed.File {
        let home = home
        try FileManager.default.makeOwn(home)
        let to = home.appending(path: name)
        // The best one comes first. A link is a file for iOS too, but not for us. What an app says it can give is not always true.
        for type in one.registeredContentTypes where type.conforms(to: .data) && !type.conforms(to: .url) {
            let file: Handed.File? = try? await withCheckedThrowingContinuation { goOn in
                _ = one.loadFileRepresentation(for: type, openInPlace: false) { @Sendable url, _, error in
                    // As soon as we are back, iOS deletes it.
                    goOn.resume(with: Result { try take(url, error, to: to, name) })
                }
            }
            if let file { return file }
        }
        if one.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) {
            return try await withCheckedThrowingContinuation { goOn in
                _ = one.loadObject(ofClass: URL.self) { @Sendable url, error in goOn.resume(with: Result { try take(url, error, to: to, name) }) }
            }
        }
        // A screenshot that was never saved is only a picture in the memory.
        return try await withCheckedThrowingContinuation { goOn in
            one.loadObject(ofClass: UIImage.self) { @Sendable image, error in
                goOn.resume(with: Result {
                    guard let data = (image as? UIImage)?.pngData() else { throw error ?? Trouble.unreadable }
                    try data.write(to: to)
                    FileManager.default.staysReadable(to)
                    let day = Date.now
                    let title = day.formatted(.verbatim("\(year: .defaultDigits)-\(month: .twoDigits)-\(day: .twoDigits) \(hour: .twoDigits(clock: .twentyFourHour, hourCycle: .zeroBased)).\(minute: .twoDigits).\(second: .twoDigits)", timeZone: .current, calendar: .init(identifier: .gregorian)))
                    return Handed.File(file: name, path: "\(title).png", bytes: data.count, changedAt: day)
                })
            }
        }
    }
}

private extension NSItemProvider {
    /// Info.plist asks the same, before Raff is in the menu at all.
    var isFile: Bool {
        registeredContentTypes.contains { type in
            // A contact is a text for iOS, but a file for us.
            type.conforms(to: .fileURL) || (type.conforms(to: .data) && ![.url, .plainText, .html, .rtf].contains(where: type.conforms))
        }
    }
}

private nonisolated func take(_ url: URL?, _ error: (any Error)?, to: URL, _ name: String) throws -> Handed.File {
    guard let url else { throw error ?? Trouble.unreadable }
    let isOpen = url.startAccessingSecurityScopedResource()
    defer { if isOpen { url.stopAccessingSecurityScopedResource() } }
    let day = try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
    try FileManager.default.copyItem(at: url, to: to)
    FileManager.default.staysReadable(to)
    guard let bytes = to.size else { throw Trouble.unreadable }
    return Handed.File(file: name, path: safe(url.lastPathComponent), bytes: bytes, changedAt: day)
}
