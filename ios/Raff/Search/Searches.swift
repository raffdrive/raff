import Foundation
import GRDB
import Observation

/// A file with the words inside, and what is written around them. Every second piece is one of them.
nonisolated struct Inner: Hashable, Sendable, Identifiable {
    var line: Line
    var text: [String]
    var page: Int?
    var id: String { line.id }

    var mark: Mark? {
        let words = text.enumerated().filter { $0.offset % 2 == 1 }.map(\.element)
        return words.isEmpty && page == nil ? nil : Mark(page: page, words: words)
    }
}

/// What was found so far.
nonisolated struct Hits: Sendable {
    var names: [Line] = []
    var inside: [Inner] = []
    /// What is about the same. Some of them can stand above already.
    var similar: [Inner] = []
    /// So many files are not read yet.
    var unread = 0
    /// Nothing more comes, unless there is something unread.
    var hasNames = false, hasInside = false, hasSimilar = false
    /// The server found more names than it sent.
    var hasMore = false
    var pages = 0
    /// Others have the words inside too, but these are the best ones.
    var hasMoreInside = false
    var trouble: (any Error)?
    var insideTrouble = false

    var isEmpty: Bool { names.isEmpty && inside.isEmpty && similar.isEmpty }
    var isWhole: Bool { hasNames && hasInside && hasSimilar }
}

/// What the server said about a search, and for which one it said that.
struct AboutSearch {
    var wanted: Wanted
    var narrow: Narrow?
    var offers: [Offer] = []
    var trouble: (any Error)?
}

/// The searches that somebody saved, and what the last one found.
@Observable final class Searches {
    /// This device remembers them, so they are there in the first frame.
    private(set) var saved: [SavedSearch]
    /// How a filter was called where somebody chose it, until the server says it.
    @ObservationIgnored var names: [String: String] = [:]
    /// Whoever comes back from a file sees the same again, at once.
    @ObservationIgnored var last: (wanted: Wanted, hits: Hits)?
    @ObservationIgnored let store: Store
    @ObservationIgnored let api: () throws -> Api

    init(_ store: Store, _ api: @escaping () throws -> Api) {
        (self.store, self.api) = (store, api)
        saved = store.setting([SavedSearch].self, "searches") ?? []
    }

    private func say(_ all: [SavedSearch]) {
        guard all != saved else { return }
        saved = all
        store.set("searches", all)
    }

    func load() async throws { say(try await api().get("searches")) }

    func save(_ name: String, _ wanted: Wanted) async throws {
        let new: SearchSaved = try await api().post("searches", NewSearch(filters: wanted.address, name: name))
        say(saved + [SavedSearch(filters: wanted.address, id: new.id, name: name)])
        try? await load()
    }

    /// What is not said stays as it is.
    func change(_ one: SavedSearch, name: String? = nil, wanted: Wanted? = nil) async throws {
        try await api().tell("PATCH", "searches/\(one.id)", ChangedSearch(filters: wanted?.address, name: name))
        say(saved.map { $0.id == one.id ? SavedSearch(filters: wanted?.address ?? $0.filters, id: $0.id, name: name ?? $0.name) : $0 })
    }

    /// It goes away at once, and comes back if the server says no.
    func remove(_ one: SavedSearch) async throws {
        let before = saved
        say(before.filter { $0.id != one.id })
        do { try await api().tell("DELETE", "searches/\(one.id)") } catch { say(before); throw error }
    }

    /// Which filters there are, how much each of them leaves, and what the typed words could also mean.
    func about(_ wanted: Wanted) async -> AboutSearch {
        do {
            let api = try api()
            async let offers: [Offer]? = wanted.words.isEmpty ? [] : try? api.get("search/offers", wanted.question())
            let narrow: Narrow = try await api.get("search/filters", wanted.question())
            for it in narrow.active { names[it.value] = it.label }
            return AboutSearch(wanted: wanted, narrow: narrow, offers: await offers ?? [])
        } catch { return AboutSearch(wanted: wanted, trouble: error) }
    }

    func forgetAll() { (saved, names, last) = ([], [:], nil) }
}

/// One search: first what this device knows, then what the server knows.
@Observable final class Finding {
    private(set) var hits: Hits?
    /// The search that `hits` belongs to.
    private(set) var wanted: Wanted?
    @ObservationIgnored private var next = Hits()

    static let page = 100
    private static let quotes = "\"“”„«»"

    init(_ first: Wanted) {
        if let last = raff.search.last, last.wanted == first { (wanted, hits) = (last.wanted, last.hits) }
    }

    func find(_ wanted: Wanted) async {
        guard wanted.isAsked else { (hits, self.wanted) = (nil, nil); return }
        // Somebody may still be typing.
        if hits != nil, self.wanted != wanted { try? await Task.sleep(for: .milliseconds(150)) }
        if Task.isCancelled { return }
        let isLike = wanted.filters[.like] != nil, text = wanted.words
        // One letter is in every file, but in Chinese it is a whole word.
        let looksInside = !isLike && (text.count > 1 || text.unicodeScalars.contains { $0.value > 127 })
        // Whoever puts words in quotes means exactly these.
        let looksAround = isLike || (looksInside && !text.contains(where: Self.quotes.contains))
        if let last = raff.search.last, last.wanted == wanted {
            next = last.hits
            next.hasNames = next.hasNames && (isLike || next.trouble == nil)
            next.hasInside = next.hasInside && !next.insideTrouble
            next.hasSimilar = next.hasSimilar && (!isLike || next.trouble == nil)
            (next.pages, next.trouble, next.insideTrouble) = (0, nil, false)
        } else {
            next = Hits(names: await here(wanted), hasNames: isLike, hasInside: !looksInside, hasSimilar: !looksAround)
        }
        if Task.isCancelled { return }
        show(wanted)
        await withDiscardingTaskGroup { group in
            if !isLike { group.addTask { await self.more(wanted) } }
            if looksInside {
                group.addTask {
                    await self.follow("search/inside", wanted) { it, found in
                        it.inside = Self.inOrder(it.inside, found)
                        (it.unread, it.hasInside, it.hasMoreInside) = (found.unread, true, found.hasMore)
                    } fail: { it, _ in (it.hasInside, it.insideTrouble) = (true, true) }
                }
            }
            if looksAround {
                group.addTask {
                    await self.follow("search/similar", wanted) { it, found in
                        it.similar = Self.inOrder(it.similar, found)
                        if isLike { it.unread = found.unread }
                        it.hasSimilar = true
                    } fail: { it, error in
                        // Next to files with these words, nobody misses it.
                        it.hasSimilar = true
                        if isLike { it.trouble = error }
                    }
                }
            }
        }
    }

    /// "Nothing" is only an answer when everything is known. Until then the last one stays.
    private func show(_ wanted: Wanted) {
        if Task.isCancelled { return }
        raff.search.last = (wanted, next)
        if !next.isEmpty || next.isWhole || hits?.isEmpty != false { (hits, self.wanted) = (next, wanted) }
    }

    /// The next names.
    func more(_ wanted: Wanted) async {
        do {
            let skip = next.pages * Self.page
            let found: [Found] = try await raff.search.api().get("search", wanted.question(["skip": skip == 0 ? nil : "\(skip)"]))
            if Task.isCancelled { return }
            await raff.files.keep(found.map(Entry.init))
            let lines = found.map { Self.line(Entry($0), $0.folder) }
            // What is there already keeps its place. The server knows better what it is called now.
            let new = Dictionary(lines.map { ($0.id, $0) }) { $1 }, old = Set(next.names.map(\.id))
            next.names = next.names.map { new[$0.id] ?? $0 } + lines.filter { !old.contains($0.id) }
            (next.hasNames, next.hasMore, next.pages, next.trouble) = (true, found.count == Self.page, next.pages + 1, nil)
        } catch {
            if isCancelled(error) { return }
            (next.hasNames, next.trouble) = (true, error)
        }
        show(wanted)
    }

    /// Tells what it finds, or once that the server does not answer.
    private func follow(
        _ path: String, _ wanted: Wanted, tell: (inout Hits, Inside) -> Void, fail: (inout Hits, any Error) -> Void
    ) async {
        var known: Inside?
        repeat {
            do {
                let found: Inside = try await raff.search.api().get(path, wanted.question())
                if Task.isCancelled { return }
                await raff.files.keep(found.files.map(Entry.init))
                tell(&next, found)
                known = found
                show(wanted)
            } catch {
                if isCancelled(error) { return }
                // What it said before is still good, and it is asked again anyway.
                if known == nil {
                    fail(&next, error)
                    return show(wanted)
                }
            }
            if known?.unread == 0 { return }
            // What is still being read shows by itself as soon as it can be found.
            try? await Task.sleep(for: .seconds(5))
        } while !Task.isCancelled
    }

    /// Whatever comes later stands at the end, so no line moves away from under a finger.
    private nonisolated static func inOrder(_ before: [Inner], _ found: Inside) -> [Inner] {
        let places = Dictionary(before.enumerated().map { ($1.id, $0) }) { $1 }
        let hits = found.files.map { Inner(line: line(Entry($0), $0.folder), text: $0.text, page: $0.page) }
        return hits.enumerated().sorted {
            (places[$0.element.id] ?? places.count, $0.offset) < (places[$1.element.id] ?? places.count, $1.offset)
        }.map(\.element)
    }

    private nonisolated static func line(_ item: Entry, _ folder: Above?) -> Line { Line(item: item, listed: listed(item.id, folder?.name)) }

    private nonisolated static func listed(_ id: String, _ folder: String?) -> Listed {
        Listed(list: "search", position: 0, item: id, folderName: folder, sharedBy: nil, openedAt: nil, hasPassword: false, expiresAt: nil, opened: 0)
    }

    /// This device knows names, and in which folder something is. All other filters are for the server.
    private func here(_ wanted: Wanted) async -> [Line] {
        if wanted.filters.keys.contains(where: { $0 != .in }) { return [] }
        let words = Self.words(wanted.text), top = wanted.filters[.in]
        guard let longest = words.max(by: { $0.count < $1.count }) else { return [] }
        let typed = longest.replacing(/[!%_]/) { "!\($0.output)" }
        let like = longest.count > 2 ? "%\(typed)%" : "\(typed)%"
        let found = try? await raff.search.store.base.read { db in
            let some = try Entry.fetchAll(db, sql: "select * from items where name like ? escape '!' order by isFolder desc, place limit 50", arguments: [like])
            return try some.filter { item in words.allSatisfy { Self.fits(item.name, $0) } }.compactMap { item -> (Entry, String?)? in
                if let top {
                    var above = item.folder, steps = 0
                    while let id = above, id != top, steps < 100 {
                        above = try String.fetchOne(db, sql: "select folder from items where id = ?", arguments: [id])
                        steps += 1
                    }
                    if above != top { return nil }
                }
                return (item, try String.fetchOne(db, sql: "select name from items where id = ?", arguments: [item.folder]))
            }
        }
        return (found ?? []).map { Line(item: $0, listed: Self.listed($0.id, $1)) }
    }

    nonisolated static func words(_ text: String) -> [String] { text.split(whereSeparator: \.isWhitespace).map(String.init) }

    /// With less than three letters, a word has to be at the beginning. The same as on the server.
    nonisolated static func isShort(_ text: String) -> Bool { !words(text).contains { $0.count > 2 } }

    private nonisolated static func fits(_ name: String, _ word: String) -> Bool {
        name.range(of: word, options: word.count > 2 ? .caseInsensitive : [.caseInsensitive, .anchored]) != nil
    }
}
