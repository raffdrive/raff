import Foundation
import Observation

/// Whole files on this device: what somebody opened, and what somebody wants to keep here. A version never
/// changes, so once it is here it is good for ever. Of the opened ones, those that nobody needed for longest
/// go first. The kept ones stay.
@Observable final class Copies {
    /// Every ID in here stays: those that somebody chose, and everything below the folders among them.
    private(set) var chosen: Set<String> = []
    private(set) var staying: Set<String> = []
    /// Of these, what is still missing on this device.
    private var missing: Set<String> = []
    /// So many of them are still on their way.
    var coming: Int { missing.count }
    private(set) var bytes = 0

    @ObservationIgnored private let opened = URL.cachesDirectory.appending(path: "opened")
    @ObservationIgnored private let kept = URL.applicationSupportDirectory.appending(path: "kept")
    @ObservationIgnored private let files: Files
    @ObservationIgnored private let api: () throws -> Api
    @ObservationIgnored private var askers: [String: Int] = [:]
    @ObservationIgnored private var bringing: [String: Task<URL, any Error>] = [:]
    @ObservationIgnored private var following: Task<Void, Never>?

    init(_ files: Files, _ api: @escaping () throws -> Api) {
        (self.files, self.api) = (files, api)
        chosen = Set((try? files.store.base.read { try String.fetchAll($0, sql: "select id from kept") }) ?? [])
        staying = chosen
    }

    private func place(_ home: URL, _ id: String, _ version: String?) -> URL {
        // The ID of a file in a zip is the way to it on the server.
        home.appending(path: "\(id.replacing("/", with: "-")) \(version ?? "")")
    }

    /// The file, if it is here already.
    func have(_ item: Entry) -> URL? {
        for home in [kept, opened] {
            let folder = place(home, item.id, item.version)
            let file = folder.appending(path: safe(item.name))
            guard let old = FileManager.default.first(in: folder) else { continue }
            // It may have got another name since then.
            if old.lastPathComponent != file.lastPathComponent { try? FileManager.default.moveItem(at: old, to: file) }
            guard file.size == item.bytes else { continue }
            try? FileManager.default.setAttributes([.modificationDate: Date.now], ofItemAtPath: folder.path(percentEncoded: false))
            return file
        }
        return nil
    }

    func isKept(_ item: Entry) -> Bool { staying.contains(item.id) && !missing.contains(item.id) }

    /// Brings it here. `tell` hears how much of it is here, from 0 to 1.
    func get(_ item: Entry, tell: @escaping @MainActor @Sendable (Double) -> Void = { _ in }) async throws -> URL {
        if let file = have(item) { return file }
        do {
            return try await bring(item, to: opened, tell)
        } catch {
            // Without a network, the one from before the last change is better than nothing.
            if error is URLError, let old = older(item) { return old }
            throw error
        }
    }

    private func older(_ item: Entry) -> URL? {
        let all = (try? FileManager.default.contentsOfDirectory(at: kept, includingPropertiesForKeys: nil)) ?? []
        return all.first { $0.lastPathComponent.hasPrefix("\(item.id) ") }.flatMap(FileManager.default.first)
    }

    private func bring(_ item: Entry, to home: URL, _ tell: @escaping @MainActor @Sendable (Double) -> Void) async throws -> URL {
        let key = "\(item.id) \(item.version ?? "")"
        let task = bringing[key] ?? Task {
            let api = try api()
            let request = api.request(api.at("files/\(item.id)/content", ["version": item.version]))
            let file = try await download(request, tell)
            defer { try? FileManager.default.removeItem(at: file) }
            guard file.size == item.bytes else { throw URLError(.networkConnectionLost) }
            let folder = place(home, item.id, item.version)
            let end = folder.appending(path: safe(item.name))
            if home == kept { try FileManager.default.makeOwn(kept) }
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            FileManager.default.staysReadable(file)
            try? FileManager.default.removeItem(at: end)
            try FileManager.default.moveItem(at: file, to: end)
            if home == opened { tidy(besides: folder) }
            return end
        }
        bringing[key] = task
        askers[key, default: 0] += 1
        defer {
            askers[key, default: 1] -= 1
            if askers[key] == 0 { (askers[key], bringing[key]) = (nil, nil) }
        }
        return try await withTaskCancellationHandler { try await task.value } onCancel: {
            // Only the last one who wants it can stop it.
            Task { @MainActor in if self.askers[key] ?? 0 <= 1 { task.cancel() } }
        }
    }

    private func tidy(besides newest: URL) {
        let keys: Set<URLResourceKey> = [.contentModificationDateKey]
        let all = (try? FileManager.default.contentsOfDirectory(at: opened, includingPropertiesForKeys: Array(keys))) ?? []
        let dated = all.map { ($0, (try? $0.resourceValues(forKeys: keys).contentModificationDate) ?? .distantPast) }
        var sum = 0
        for (folder, day) in dated.sorted(by: { $0.1 > $1.1 }) {
            sum += FileManager.default.first(in: folder)?.size ?? 0
            // Another app can still be reading what it got a moment ago.
            if sum > 500_000_000, folder != newest, day < .now - 600 { try? FileManager.default.removeItem(at: folder) }
        }
    }

    // MARK: What stays on this device

    func keep(_ items: [Entry]) { choose(chosen.union(items.map(\.id))) }

    func leave(_ items: [Entry]) { choose(chosen.subtracting(items.map(\.id))) }

    private func choose(_ new: Set<String>) {
        chosen = new
        try? files.store.base.write { db in
            try db.execute(sql: "delete from kept")
            for id in new { try db.execute(sql: "insert into kept values (?)", arguments: [id]) }
        }
        catchUp()
    }

    /// Brings what is missing, and what changed. Everything else goes. Without a network it tries again until it is done.
    func catchUp() {
        following?.cancel()
        following = Task {
            while !Task.isCancelled, await !bringAll() { try? await Task.sleep(for: .seconds(30)) }
        }
    }

    /// False if something did not work.
    private func bringAll() async -> Bool {
        var all: [Entry] = []
        var isSure = true
        for item in await files.these(Array(chosen)) {
            all.append(item)
            if item.isFolder { do { all += try await files.below(item.id).map(\.item) } catch { isSure = false } }
        }
        if Task.isCancelled { return true }
        let wanted = all.filter { !$0.isFolder && $0.scan != .infected }
        let coming = wanted.filter { FileManager.default.first(in: place(kept, $0.id, $0.version)) == nil }
        (staying, missing) = (Set(all.map(\.id)).union(chosen), Set(coming.map(\.id)))
        bytes = wanted.map(\.bytes).reduce(0, +)
        for item in coming {
            if Task.isCancelled { return true }
            if let old = have(item) {
                try? FileManager.default.makeOwn(kept)
                try? FileManager.default.moveItem(at: old.deletingLastPathComponent(), to: place(kept, item.id, item.version))
            } else {
                do { _ = try await bring(item, to: kept) { _ in } } catch { isSure = false; continue }
            }
            missing.remove(item.id)
        }
        if Task.isCancelled || !isSure { return isSure }
        // An older version only goes when everything new is here, or the last one that somebody has could be gone.
        let names = Set(wanted.map { place(kept, $0.id, $0.version).lastPathComponent })
        for old in (try? FileManager.default.contentsOfDirectory(at: kept, includingPropertiesForKeys: nil)) ?? []
        where !names.contains(old.lastPathComponent) { try? FileManager.default.removeItem(at: old) }
        return true
    }

    func forgetAll() {
        following?.cancel()
        for task in bringing.values { task.cancel() }
        (chosen, staying, missing, bytes) = ([], [], [], 0)
        for home in [opened, kept] { try? FileManager.default.removeItem(at: home) }
    }
}

/// A name from another system can have letters in it that are no part of a name here.
nonisolated func safe(_ name: String) -> String {
    let good = name.replacing("/", with: "_").replacing(":", with: "_")
    return good == "." || good == ".." ? "_" : good
}

nonisolated extension FileManager {
    func first(in folder: URL) -> URL? { try? contentsOfDirectory(at: folder, includingPropertiesForKeys: nil).first }
}

nonisolated extension URL {
    var size: Int? { try? resourceValues(forKeys: [.fileSizeKey]).fileSize }
}
