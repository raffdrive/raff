import Foundation
import GRDB
import Observation

/// What a screen shows of a folder or a list.
nonisolated struct Listing: Equatable, Sendable {
    var lines: [Line]
    var level: Level
    /// Nothing more of it is on its way.
    var isWhole: Bool
    /// The folder, as a line of the one above. Lists and the top folder of a drive have none.
    var itself: Entry?
}

/// The lists that are no folder. What belongs to them, only the server knows.
nonisolated enum Lists: String, CaseIterable, Codable, Sendable {
    case shared, recent, starred, links
}

/// Everything with this tag is a list too. Its ID says where the server has it.
nonisolated func withTag(_ tag: String) -> String { "tags/\(tag)/items" }

private nonisolated func isTag(_ id: String) -> Bool { id.hasPrefix("tags/") }

private nonisolated func isList(_ id: String) -> Bool { isTag(id) || Lists(rawValue: id) != nil }

/// Files and folders, as this device knows them. Screens only look at what is here, so everything is there at
/// once and without a network. Behind them it asks the server what is new.
@Observable final class Files {
    private(set) var isOffline = false
    /// So many news somebody has not seen yet.
    var unseen = 0
    /// My own drive and the shared ones.
    private(set) var drives: [Drive]
    /// My own words for files, by name. Nothing as long as this device never asked.
    private(set) var tags: [Tag]?

    @ObservationIgnored let store: Store
    @ObservationIgnored private let api: () throws -> Api
    @ObservationIgnored private let wasLoggedOut: () -> Void
    /// The last ones that somebody saw. They are there before the first frame.
    @ObservationIgnored private var shown: [String: Listing] = [:]
    @ObservationIgnored private var onScreen: [String: Int] = [:]
    @ObservationIgnored private var loading: [String: Task<Void, any Error>] = [:]
    @ObservationIgnored private var catching: Task<Void, any Error>?
    @ObservationIgnored private var pause: Task<Void, Never>?
    /// What somebody did a moment ago, until the server says it too. Nothing means that it is gone.
    @ObservationIgnored private let soon = Soon()

    init(_ store: Store, _ api: @escaping () throws -> Api, _ wasLoggedOut: @escaping () -> Void) {
        (self.store, self.api, self.wasLoggedOut) = (store, api, wasLoggedOut)
        drives = store.setting([Drive].self, "drives") ?? []
        tags = store.setting([Tag].self, "tags")
        // The app was closed before the server had heard of everything.
        if store.setting(Bool.self, "unsure") == true { try? store.base.write { try makeAllOld($0) } }
    }

    // MARK: What screens show

    /// What is known without waiting. The beginning of a folder takes about a millisecond to read.
    func now(_ id: String, _ sort: Sort) -> Listing? {
        if let old = shown[key(id, sort)] { return old }
        return try? store.base.read { try read($0, id, sort, most: 60) }
    }

    /// A folder or a list, now and whenever something in it changes. Nothing as long as this device never saw it.
    func follow(_ id: String, _ sort: Sort) -> AsyncThrowingStream<Listing?, any Error> {
        let all = ValueObservation.tracking { try read($0, id, sort, most: nil) }.removeDuplicates()
        let values = all.values(in: store.base, bufferingPolicy: .bufferingNewest(1))
        return AsyncThrowingStream { stream in
            onScreen[id, default: 0] += 1
            let work = Task {
                do {
                    for try await listing in values {
                        shown[key(id, sort)] = listing
                        stream.yield(listing)
                    }
                    stream.finish()
                } catch { stream.finish(throwing: error) }
            }
            stream.onTermination = { _ in
                work.cancel()
                Task { @MainActor in self.onScreen[id, default: 1] -= 1 }
            }
        }
    }

    /// Some files as they are now, in this order. What is gone is missing.
    func follow(these ids: [String]) -> AsyncStream<[Entry]> {
        let values = ValueObservation.tracking { db in
            let known = try Entry.filter(keys: ids).fetchAll(db)
            let byId = Dictionary(uniqueKeysWithValues: known.map { ($0.id, $0) })
            return ids.compactMap { byId[$0] }
        }.removeDuplicates().values(in: store.base, bufferingPolicy: .bufferingNewest(1))
        return AsyncStream { stream in
            let work = Task {
                do { for try await some in values { stream.yield(some) } } catch {}
                stream.finish()
            }
            stream.onTermination = { _ in work.cancel() }
        }
    }

    func these(_ ids: [String]) async -> [Entry] {
        (try? await store.base.read { try Entry.filter(keys: ids).fetchAll($0) }) ?? []
    }

    private func key(_ id: String, _ sort: Sort) -> String { isList(id) && id != "shared" ? id : "\(id) \(sort)" }

    // MARK: Asking the server

    /// Somebody looks at this folder. The server is only asked if this device does not know it well.
    func open(_ id: String) async throws {
        if isList(id) { return try await load(id) }
        let known = try await store.base.read { try KnownFolder.fetchOne($0, key: id) }
        let isGood = known.map { $0.isWhole && $0.askedAt > Date.now.timeIntervalSince1970 - 3600 } ?? false
        if !isGood { try await load(id) }
    }

    /// Folders that somebody could open next. A long one comes only in part.
    func prepare(_ ids: [String]) async {
        for id in ids {
            if Task.isCancelled { return }
            let isKnown = try? await store.base.read { try KnownFolder.exists($0, key: id) }
            if isKnown == false { try? await once(id) { try await self.fetch(id, onlyBeginning: true) } }
        }
    }

    func load(_ id: String) async throws {
        try await once(id) { try await isList(id) ? self.fetchList(id) : self.fetch(id, onlyBeginning: false) }
    }

    /// Two screens that want the same ask once. It goes on when somebody leaves the screen.
    private func once(_ id: String, _ work: @escaping () async throws -> Void) async throws {
        let task = loading[id] ?? Task { try await work() }
        loading[id] = task
        defer { if loading[id] == task { loading[id] = nil } }
        try await task.value
    }

    private func fetchList(_ id: String) async throws {
        let found: [Found] = try await api().get(id)
        try await store.base.write { [soon] db in
            for it in found { try soon.now(Entry(it))?.insert(db) }
            try Listed.filter(Column("list") == id).deleteAll(db)
            for (position, it) in found.enumerated() {
                try Listed(
                    list: id, position: position, item: it.id, folderName: it.folder?.name, sharedBy: it.sharedBy,
                    openedAt: it.openedAt.map(date), hasPassword: it.link?.hasPassword == true,
                    expiresAt: it.link?.expiresAt.map(date), opened: it.link?.opened ?? 0
                ).insert(db)
            }
            try KnownFolder(id: id, level: .view, isWhole: true, askedAt: Date.now.timeIntervalSince1970).insert(db)
        }
    }

    private func fetch(_ id: String, onlyBeginning: Bool) async throws {
        let before = store.setting(String.self, "place")
        var seen: Set<String> = []
        var begin: String?
        var after: String?
        repeat {
            let part: Folder
            do {
                part = try await api().get("folders/\(id)", ["after": after, "most": after == nil ? "200" : "1000"])
            } catch {
                if [403, 404].contains(statusOf(error)) { try await store.base.write { try forget($0, id) } }
                throw error
            }
            if begin == nil {
                begin = part.changes
                // The first folder on this device: from here on it wants to know what changes.
                if before == nil { store.set("place", part.changes) }
            }
            after = part.next
            seen.formUnion(part.items.map(\.id))
            try await store.base.write { [soon, seen, after] db in
                for it in part.items { try soon.now(Entry(it, folder: id, drive: part.drive, level: part.level))?.insert(db) }
                if let itself = part.itself { try soon.now(Entry(itself))?.insert(db) }
                let isWhole = after == nil
                if isWhole {
                    let there = try String.fetchAll(db, sql: "select id from items where folder = ?", arguments: [id])
                    for gone in there where !seen.contains(gone) && !soon.has(gone) { try forget(db, gone) }
                }
                let wasWhole = try KnownFolder.fetchOne(db, key: id)?.isWhole == true
                let askedAt = isWhole ? Date.now.timeIntervalSince1970 : 0
                try KnownFolder(id: id, level: part.level, isWhole: isWhole || wasWhole, askedAt: askedAt).insert(db)
            }
        } while after != nil && !onlyBeginning
        // Something changed while the parts came. Some of them can be older than that.
        if store.setting(String.self, "place") != (before ?? begin) { try await catchUp(from: begin) }
    }

    /// As long as somebody looks at the app. What others change shows by itself.
    func follow() async {
        var misses = 0
        Task { try? await loadDrives() }
        Task { try? await loadTags() }
        while !Task.isCancelled {
            do {
                try await askNow()
                misses = 0
                if isOffline { isOffline = false }
                if tags == nil { try await loadTags() }
                if let old = try await store.base.read({ db in
                    try String.fetchOne(db, sql: "select id from known where askedAt = 0 and id in (select id from items) limit 1")
                }) { try await load(old) }
                for list in Lists.allCases where shown[key(list.rawValue, .name)] == nil {
                    let isKnown = try await store.base.read { try KnownFolder.exists($0, key: list.rawValue) }
                    if !isKnown { try await load(list.rawValue) }
                }
            } catch {
                if statusOf(error) == 401 { wasLoggedOut() }
                // One lost question happens to everybody, and nobody needs to read about it.
                if error is URLError { misses += 1 } else if !isCancelled(error) { NSLog("%@", "Raff cannot follow: \(error)") }
                if isOffline != (misses > 1) { isOffline.toggle() }
            }
            let nap = Task { _ = try? await Task.sleep(for: .seconds(3)) }
            pause = nap
            await withTaskCancellationHandler { await nap.value } onCancel: { nap.cancel() }
        }
    }

    /// The network came or went: do not wait for the next turn.
    func lookAgain() { pause?.cancel() }

    /// Asks right now, for example after we changed something ourselves.
    func askNow() async throws { try await catchUp(from: nil) }

    /// One after the other, so nothing older comes after something newer.
    private func catchUp(from place: String?) async throws {
        let before = catching
        let task = Task {
            _ = await before?.result
            try await self.reallyCatchUp(from: place)
        }
        catching = task
        try await task.value
    }

    private func reallyCatchUp(from: String?) async throws {
        var place = from ?? store.setting(String.self, "place")
        var news: Changes
        repeat {
            news = try await api().get("changes", ["after": place])
            place = news.next
            if unseen != news.unseen { unseen = news.unseen }
            try await take(news, isNewPlace: from == nil)
        } while news.hasMore
    }

    private func take(_ news: Changes, isNewPlace: Bool) async throws {
        if news.changes.isEmpty, !news.startAgain {
            if isNewPlace, store.setting(String.self, "place") != news.next { store.set("place", news.next) }
            return
        }
        try await store.base.write { [soon] db in
            if news.startAgain { try makeAllOld(db) }
            let here = Set(news.items.map(\.id))
            for id in Set(news.changes.map(\.item)) where !here.contains(id) && !soon.has(id) { try forget(db, id) }
            for it in news.items.map(Entry.init) {
                let level = try Level.fetchOne(db, sql: "select level from items where id = ?", arguments: [it.id])
                try soon.now(it)?.insert(db)
                // What somebody may do counts for everything below too.
                if it.isFolder, let level, level != it.level { try makeOld(db, it.id) }
            }
            if isNewPlace { try Store.set(db, "place", String(decoding: JSONEncoder().encode(news.next), as: UTF8.self)) }
        }
        // What only the server can say: which files belong to a list, and how full a drive is.
        for (id, count) in onScreen where count > 0 && (isList(id) || news.startAgain) { Task { try? await load(id) } }
        Task { try? await loadDrives() }
    }

    func loadDrives() async throws {
        let new: [Drive] = try await api().get("drives")
        if new != drives { drives = new; store.set("drives", new) }
    }

    /// Everybody has at least one, so none means offline.
    func drivesOnceKnown() async -> [Drive] {
        if drives.isEmpty { try? await loadDrives() }
        return drives
    }

    // MARK: Changing something

    /// What somebody does shows at once, and then the server hears of it. What it refuses goes back to how it
    /// was. `now` is how it will be, and nothing means that it is gone.
    func change(
        _ items: [Entry], _ now: (Entry) -> Entry?, _ send: @escaping @MainActor @Sendable (Entry) async throws -> Void
    ) async -> (done: [Entry], trouble: (any Error)?) {
        let next = items.map { (old: $0, new: now($0)) }
        let turn = soon.begin(next.map { ($0.old.id, $0.new) })
        try? await store.base.write { db in
            try Store.set(db, "unsure", "true")
            for (old, new) in next {
                if let new { try new.insert(db) } else { try Entry.deleteOne(db, key: old.id) }
            }
        }
        let failed = await each(items, send)
        try? await store.base.write { [soon] db in
            for (old, new) in next where soon.end(old.id, turn) {
                if failed[old.id] != nil {
                    try old.insert(db)
                } else if new == nil {
                    try forget(db, old.id)
                }
            }
            if soon.isEmpty { try Store.set(db, "unsure", nil) }
        }
        Task { try? await askNow() }
        return (items.filter { failed[$0.id] == nil }, items.lazy.compactMap { failed[$0.id] }.first)
    }

    /// Does this for all of them, six at the same time. Those that did not work come back.
    func each(_ items: [Entry], _ send: @escaping @MainActor @Sendable (Entry) async throws -> Void) async -> [String: any Error] {
        let tried: @MainActor @Sendable (Entry) async -> (String, (any Error)?) = { item in
            do { try await send(item); return (item.id, nil) } catch { return (item.id, error) }
        }
        var failed: [String: any Error] = [:]
        await withTaskGroup(of: (String, (any Error)?).self) { group in
            for item in items.prefix(6) { group.addTask { await tried(item) } }
            var rest = items.dropFirst(6)
            for await (id, error) in group {
                failed[id] = error
                if let next = rest.popFirst() { group.addTask { await tried(next) } }
            }
        }
        return failed
    }

    /// The ID of the new one.
    func addFolder(_ folder: String, _ name: String) async throws -> String {
        let new: Added = try await api().post("folders/\(folder)/folders", NewFolder(name: name))
        try? await askNow()
        return new.id
    }

    /// For the list of what was opened last. Nothing depends on it.
    func wasOpened(_ id: String) {
        Task {
            try? await api().tell("PUT", "items/\(id)/opened")
            try? await load("recent")
        }
    }

    /// Files that somebody found. The next time they are here already.
    func keep(_ found: [Entry]) async {
        try? await store.base.write { [soon] db in for it in found { try soon.now(it)?.insert(db) } }
    }

    // MARK: Tags

    func loadTags() async throws {
        let new: [Tag] = try await api().get("tags")
        if new != tags { tags = new; store.set("tags", new) }
    }

    /// The ID of the new one, or of the one that has this name already.
    func addTag(_ name: String) async throws -> String {
        let new: NewTag = try await api().post("tags", TagName(name: name))
        try await loadTags()
        return new.id
    }

    func renameTag(_ id: String, _ name: String) async throws {
        try await api().tell("PATCH", "tags/\(id)", TagName(name: name))
        try await loadTags()
    }

    func removeTag(_ id: String) async throws {
        try await api().tell("DELETE", "tags/\(id)")
        try await store.base.write { try forget($0, withTag(id)) }
        try await loadTags()
    }

    // MARK: Where something is

    /// The folders from the top of a drive down to this one, as far as this device knows them. My own top has no name.
    func wayTo(_ folder: String?) async -> [Above] {
        let drives = await drivesOnceKnown()
        var way: [Above] = []
        var next = folder
        while let id = next, way.count < 100 {
            if let drive = drives.first(where: { $0.folder == id }) {
                way.insert(Above(id: id, name: drive.isMine ? "" : drive.name), at: 0)
                break
            }
            guard let entry = await these([id]).first else { break }
            way.insert(Above(id: id, name: entry.name), at: 0)
            next = entry.folder
        }
        return way
    }

    /// Where it is, from the top. The folders that this device does not know, the server does.
    func placeOf(_ item: Entry) async -> [String] {
        guard let folder = item.folder else { return [t("shared")] }
        var way = await wayTo(folder)
        func drive() -> Drive? { drives.first { $0.folder == way.first?.id } }
        var isWhole = drive() != nil
        if !isWhole, let answer: Folder = try? await api().get("folders/\(folder)", ["most": "1"]) {
            (way, isWhole) = (answer.way, true)
        }
        // Whoever got a folder from somebody else does not see what is above it.
        guard let top = drive() else { return (isWhole ? [t("shared")] : []) + way.map(\.name) }
        return [top.isMine ? t("my_files") : top.name] + way.dropFirst().map(\.name)
    }

    /// Everything in a folder and below it, each with the way to it: `Day 1/Morning`. What is not known yet, it asks.
    func below(_ folder: String) async throws -> [(way: String, item: Entry)] {
        var all: [(way: String, item: Entry)] = []
        var level = [(way: "", id: folder)]
        while !level.isEmpty {
            var next: [(way: String, id: String)] = []
            for (way, id) in level {
                let isKnown = try await store.base.read { try KnownFolder.fetchOne($0, key: id) }
                if isKnown.map({ $0.isWhole && $0.askedAt > 0 }) != true { try await load(id) }
                let here = try await store.base.read { try Entry.filter(Column("folder") == id).order(Column("place")).fetchAll($0) }
                for it in here {
                    all.append((way, it))
                    if it.isFolder { next.append((way.isEmpty ? it.name : "\(way)/\(it.name)", it.id)) }
                }
            }
            level = next
        }
        return all
    }

    /// Somebody logged out. The next person must not see any of this.
    func forgetAll() async {
        let late = loading.values.map { $0 } + [catching].compactMap { $0 }
        for task in late { task.cancel() }
        // An answer that is being written down right now must not come after this.
        for task in late { _ = await task.result }
        catching = nil
        (loading, shown, drives, tags, unseen) = ([:], [:], [], nil, 0)
    }
}

/// What somebody did a moment ago. Answers of the server that are older than that must not undo it.
private nonisolated final class Soon: @unchecked Sendable {
    private let lock = NSLock()
    private var all: [String: (turn: Int, new: Entry?)] = [:]
    private var turns = 0

    func begin(_ some: [(String, Entry?)]) -> Int {
        lock.withLock {
            turns += 1
            for (id, new) in some { all[id] = (turns, new) }
            return turns
        }
    }

    /// False if somebody did something else with it meanwhile. That is newer.
    func end(_ id: String, _ turn: Int) -> Bool {
        lock.withLock {
            guard all[id]?.turn == turn else { return false }
            all[id] = nil
            return true
        }
    }

    var isEmpty: Bool { lock.withLock { all.isEmpty } }
    func has(_ id: String) -> Bool { lock.withLock { all[id] != nil } }
    func now(_ item: Entry) -> Entry? { lock.withLock { all[item.id].map(\.new) ?? item } }
}

// MARK: Reading and forgetting

/// Folders first, always. By name they come in the order of an index.
private nonisolated func read(_ db: Database, _ id: String, _ sort: Sort, most: Int?) throws -> Listing? {
    guard let known = try KnownFolder.fetchOne(db, key: id) else { return nil }
    let limit = most.map { " limit \($0)" } ?? ""
    guard isList(id) else {
        let items = try Entry.fetchAll(db, sql: "select * from items where folder = ? order by isFolder desc, \(sort.order)\(limit)", arguments: [id])
        let isWhole = known.isWhole && most.map { items.count < $0 } ?? true
        return Listing(lines: items.map { Line(item: $0) }, level: known.level, isWhole: isWhole, itself: try Entry.fetchOne(db, key: id))
    }
    let listed = try Listed.filter(Column("list") == id).order(Column("position")).fetchAll(db)
    let items = try Entry.filter(keys: listed.map(\.item)).fetchAll(db)
    let byId = Dictionary(uniqueKeysWithValues: items.map { ($0.id, $0) })
    var lines = listed.compactMap { one in byId[one.item].map { Line(item: $0, listed: one) } }
    // What somebody takes out of a list goes at once.
    if id == Lists.starred.rawValue { lines.removeAll { !$0.item.isStarred } }
    if isTag(id) { lines.removeAll { !$0.item.tagIds.contains { withTag($0) == id } } }
    if id == Lists.shared.rawValue || isTag(id) { lines.sort { sort.isBefore($0.item, $1.item) } }
    return Listing(lines: lines, level: .view, isWhole: true)
}

private nonisolated let below = """
    with recursive below(id) as (select ? union select items.id from items join below on items.folder = below.id)
    """

/// Everything below a folder goes with it.
private nonisolated func forget(_ db: Database, _ id: String) throws {
    try db.execute(sql: "\(below) delete from known where id in below", arguments: [id])
    try db.execute(sql: "\(below) delete from items where id in below", arguments: [id])
}

/// This folder and everything below it has to be asked for again.
private nonisolated func makeOld(_ db: Database, _ id: String) throws {
    try db.execute(sql: "\(below) update known set askedAt = 0 where id in below", arguments: [id])
}

private nonisolated func makeAllOld(_ db: Database) throws { try db.execute(sql: "update known set askedAt = 0") }

nonisolated extension Level: DatabaseValueConvertible {}

/// How a list is sorted. Folders come first, always.
nonisolated enum Sort: String, Codable, CaseIterable, Sendable {
    case name, newest, oldest, largest

    var order: String {
        switch self {
        case .name: "place"
        case .newest: "changedAt desc, place"
        case .oldest: "changedAt, place"
        case .largest: "bytes desc, place"
        }
    }

    func isBefore(_ one: Entry, _ other: Entry) -> Bool {
        if one.isFolder != other.isFolder { return one.isFolder }
        switch self {
        case .newest where one.changedAt != other.changedAt: return one.changedAt > other.changedAt
        case .oldest where one.changedAt != other.changedAt: return one.changedAt < other.changedAt
        case .largest where one.bytes != other.bytes: return one.bytes > other.bytes
        default: return one.place < other.place
        }
    }
}
