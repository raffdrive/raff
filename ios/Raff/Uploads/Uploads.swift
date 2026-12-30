import Foundation
import GRDB
import Observation
import UIKit

/// Everything that is on its way to the server. What waits stands in the store, so it goes on where it stopped
/// after a lost network, a closed app or a restart of the iPhone.
@Observable final class Uploads {
    private(set) var now = Going()
    /// Somebody pressed the cross and is asked first.
    var isStopping = false
    private(set) var photos = Going()

    @ObservationIgnored let line = SendLine()
    @ObservationIgnored let store: Store
    @ObservationIgnored private let files: Files
    @ObservationIgnored private let api: () throws -> Api
    /// How full a bundle is, at most. Finds the right size for this connection by itself.
    @ObservationIgnored private var fill = 0.1
    /// What lay in the outbox when the app started.
    @ObservationIgnored private let before: Set<String>
    @ObservationIgnored private var running: [Int64: Date] = [:]
    @ObservationIgnored private var isPumping = false
    @ObservationIgnored private var hasMore = false
    /// Answers that are being written down right now.
    @ObservationIgnored private var landing = 0
    /// What iOS said about something before everything else was known.
    @ObservationIgnored private var landed: Set<Int64> = []
    @ObservationIgnored private var adding: Task<Void, Never>?
    @ObservationIgnored private var isReady = false
    @ObservationIgnored private var misses = 0
    @ObservationIgnored private var later: Task<Void, Never>?
    @ObservationIgnored private var clock: Task<Void, Never>?
    /// A folder does not take photos any more, or there is room for new ones.
    @ObservationIgnored var onLostFolder: (String) -> Void = { _ in }
    @ObservationIgnored var onPhotosGone: () -> Void = {}
    @ObservationIgnored var onlyWifiForPhotos: () -> Bool = { true }

    /// Bigger ones go alone, and go on where they stopped.
    private static let big = 8 << 20
    /// So much of a big one goes at once. While the app is closed iOS starts the next piece only after minutes, so
    /// they are large. Some proxies refuse that, and those get small ones.
    private static let piece = 1 << 30, small = 64 << 20
    /// Where the last piece of a big one began that did not arrive.
    @ObservationIgnored private var broke: [Int64: Int] = [:]
    /// iOS lets an app that sleeps begin something new only now and then, so it gets a lot before that.
    private var most: Int { UIApplication.shared.applicationState == .background ? 40 : 4 }

    init(_ store: Store, _ files: Files, _ api: @escaping () throws -> Api) {
        (self.store, self.files, self.api) = (store, files, api)
        before = Set((try? FileManager.default.contentsOfDirectory(atPath: Upload.outbox.path(percentEncoded: false))) ?? [])
        now.isPaused = store.setting(Bool.self, "paused") ?? false
        line.onDone = { [weak self] in self?.arrived($0, $1) }
        line.isBusy = { [weak self] in self.map { $0.isPumping || $0.landing > 0 } ?? false }
        Task { await self.findOut() }
    }

    /// What iOS is still sending from the last time, and what only seemed to be on its way.
    private func findOut() async {
        let ids = await line.session.allTasks.compactMap(SendLine.parcel).flatMap(\.ids)
        for id in ids { running[id] = .now }
        let sending = (try? await store.base.read { try Upload.filter(Column("step") == Step.sending).fetchAll($0) }) ?? []
        let rest = sending.compactMap(\.id).filter { !ids.contains($0) }
        if !rest.isEmpty {
            // Those that arrived while the app was closed are in no list any more, but iOS tells about them in a moment.
            try? await Task.sleep(for: .seconds(1))
            try? await store.base.write { [landed] db in
                for id in rest where !landed.contains(id) {
                    try db.execute(sql: "update uploads set step = 'ready' where id = ? and step = 'sending'", arguments: [id])
                }
            }
        }
        (isReady, landed) = (true, [])
        await sweep()
        await count()
        pump()
    }

    func wakeUp() {
        later?.cancel()
        line.wakeUp()
        pump()
    }

    /// The app goes to sleep, and has half a minute to give iOS as much as it can.
    func handOver() {
        guard isBusy else { return }
        let grace = Grace()
        pump()
        Task {
            // Files can still be copied from another app meanwhile.
            repeat { try? await Task.sleep(for: .milliseconds(300)) } while isPumping || now.reading != nil
            grace.end()
        }
    }

    /// Something still has to go, and nobody paused it.
    var isBusy: Bool { (now.isShown && !now.isOver && !now.isPaused) || (photos.isShown && !photos.isOver) }

    /// For a server that was gone, iOS waits longer and longer. When it wakes us for a moment, what does not move
    /// begins anew. Without an answer from the server it is better off with iOS.
    func revive() async {
        await count()
        guard isBusy else { return }
        line.wakeUp()
        try? await Task.sleep(for: .seconds(13))
        guard (try? await raff.login.lookAgain()) != nil else { return }
        await line.endDead()
        try? await Task.sleep(for: .seconds(4))
    }

    /// Copies from before that belong to nothing any more, because the app was closed at the wrong moment.
    private func sweep() async {
        guard let names = try? await store.base.read({ try String.fetchSet($0, sql: "select file from uploads") }) else { return }
        let onItsWay = Set(await line.session.allTasks.compactMap { SendLine.parcel(of: $0)?.made })
        for name in before.subtracting(names).subtracting(onItsWay) { try? FileManager.default.removeItem(at: Upload.outbox.appending(path: name)) }
    }

    // MARK: What somebody chose

    /// Uploads these files into this folder, but nothing that is there already.
    func add(_ urls: [URL], to folder: String) {
        // Two from different places can have the same name. Whoever picked both wants both.
        let twins = Dictionary(grouping: urls, by: \.lastPathComponent).filter { $1.count > 1 }
        add(urls.count, to: folder) { Picked(url: urls[$0], ifExists: twins[urls[$0].lastPathComponent] == nil ? .newVersion : .keepBoth) }
    }

    /// Photos, one after the other as they come. Two cameras can use the same name for different ones.
    func add(photos count: Int, to folder: String, _ load: @escaping (Int) async throws -> URL) {
        add(count, to: folder) { Picked(url: try await load($0), ifExists: .keepBoth, isOurs: true) }
    }

    private nonisolated struct Picked: Sendable {
        var url: URL
        var ifExists: IfExists
        /// It lies in a folder of its own that nobody needs afterwards.
        var isOurs = false
    }

    private func add(_ count: Int, to folder: String, _ load: @escaping (Int) async throws -> Picked) {
        let before = adding
        adding = Task {
            await before?.value
            if Task.isCancelled { return }
            let grace = Grace()
            defer { grace.end() }
            await clearIfOver()
            now.reading = 0
            defer { now.reading = nil }
            for index in 0..<count where !Task.isCancelled {
                do {
                    let one = try await load(index)
                    let isOpen = one.url.startAccessingSecurityScopedResource()
                    await take(one, to: folder)
                    if isOpen { one.url.stopAccessingSecurityScopedResource() }
                    if one.isOurs { try? FileManager.default.removeItem(at: one.url.deletingLastPathComponent()) }
                } catch {
                    await put([Upload(batch: .mine, file: "", folder: folder, path: "\(t("add_photos")) \(index + 1)", step: .failed, why: explain(Trouble.unreadable))])
                }
            }
        }
    }

    /// One file, or a whole folder with everything in it. A few at a time are written down, so what was read
    /// goes even if iOS closes the app before the end.
    @concurrent private nonisolated func take(_ one: Picked, to folder: String) async {
        let url = one.url
        guard (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true else {
            return await found([copy(url, url.lastPathComponent, to: folder, one.ifExists)])
        }
        var some = [Upload(batch: .mine, file: "", folder: folder, path: url.lastPathComponent, isFolder: true)]
        func path(_ below: URL) -> String {
            ([url.lastPathComponent] + below.pathComponents.dropFirst(url.pathComponents.count)).joined(separator: "/")
        }
        var closed: [(URL, any Error)] = []
        let below = FileManager.default.enumerator(at: url, includingPropertiesForKeys: [.isDirectoryKey]) { closed.append(($0, $1)); return true }
        while let next = below?.nextObject() as? URL, !Task.isCancelled {
            if next.lastPathComponent == ".DS_Store" { continue }
            if (try? next.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true {
                some.append(Upload(batch: .mine, file: "", folder: folder, path: path(next), isFolder: true))
            } else {
                some.append(copy(next, path(next), to: folder, one.ifExists))
            }
            if some.count >= 50 || some[some.count - 1].bytes > 8 << 20 { await found(some); some = [] }
        }
        some += closed.map { Upload(batch: .mine, file: "", folder: folder, path: path($0), step: .failed, why: ($1 as NSError).localizedDescription) }
        await found(some)
    }

    private func found(_ some: [Upload]) async {
        // Somebody cancelled it meanwhile.
        if Task.isCancelled { return clean(some) }
        now.reading = (now.reading ?? 0) + some.count { !$0.isFolder }
        if await !put(some) { clean(some); raff.notices.tell(explain(Trouble.full)) }
    }

    private nonisolated func copy(_ url: URL, _ path: String, to folder: String, _ ifExists: IfExists) -> Upload {
        let name = UUID().uuidString
        let end = Upload.outbox.appending(path: name)
        let day = try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
        var upload = Upload(batch: .mine, file: name, folder: folder, path: path, changedAt: day, ifExists: ifExists)
        do {
            try FileManager.default.makeOwn(Upload.outbox)
            var error: NSError?
            var failed: (any Error)?
            // It can still lie in a cloud. Then iOS brings it first.
            NSFileCoordinator().coordinate(readingItemAt: url, options: .withoutChanges, error: &error) { there in
                do { try FileManager.default.copyItem(at: there, to: end) } catch { failed = error }
            }
            if let error = error ?? failed as NSError? { throw error }
            FileManager.default.staysReadable(end)
            upload.bytes = end.size ?? 0
        } catch {
            try? FileManager.default.removeItem(at: end)
            (upload.file, upload.step, upload.why) = ("", .failed, (error as NSError).localizedDescription)
        }
        return upload
    }

    /// `also` is written down together with them, so nothing is forgotten and nothing goes twice. False if
    /// this device has no room left to remember them.
    @discardableResult
    func put(_ some: [Upload], also: @escaping @Sendable (Database) throws -> Void = { _ in }) async -> Bool {
        do {
            try await store.base.write { db in
                for var it in some { try it.insert(db) }
                try also(db)
            }
        } catch { return false }
        await count()
        pump()
        return true
    }

    // MARK: Sending

    /// Fills up what is on its way. Everybody who changes something calls it.
    private func pump() {
        guard isReady else { return }
        if isPumping { hasMore = true; return }
        isPumping = true
        Task {
            repeat {
                hasMore = false
                do {
                    for batch in [Batch.mine, .photos] where batch == .photos || !now.isPaused { try await go(batch) }
                    if misses > 0 { misses = 0; now.isWaiting = false }
                } catch { waitABit(error) }
            } while hasMore
            isPumping = false
            await count()
            watch()
        }
    }

    private func go(_ batch: Batch) async throws {
        while let some = try await next(batch, .new, bytes: 0..<Int.max, most: 500) { try await compare(some) }
        while !(batch == .mine && now.isPaused), running.count < 250 * most, await line.count(batch) < most {
            if let small = try await next(batch, .ready, bytes: 0..<Self.big, most: max(1, Int(500 * fill))) {
                try await sendBundle(small)
            } else if let big = try await next(batch, .ready, bytes: Self.big..<Int.max, most: 1)?.first {
                try await sendBig(big)
            } else { return }
        }
    }

    /// The next ones, all for the same folder.
    private func next(_ batch: Batch, _ step: Step, bytes: Range<Int>, most: Int) async throws -> [Upload]? {
        let some = try await store.base.read { db in
            try Upload.fetchAll(db, sql: """
                with free as (select * from uploads where batch = ? and step = ? and bytes >= ? and bytes < ?)
                select * from free where folder = (select folder from free order by id limit 1) order by id limit ?
                """, arguments: [batch.rawValue, step, bytes.lowerBound, bytes.upperBound, most])
        }
        return some.isEmpty ? nil : some
    }

    /// Folders are made, and nothing goes that is there already.
    private func compare(_ some: [Upload]) async throws {
        try await orFail(some) { api in
            let (folder, api) = (some[0].folder, api.patient())
            let folders = some.filter(\.isFolder), files = some.filter { !$0.isFolder }
            if !folders.isEmpty {
                let tree: Tree = try await api.post("folders/\(folder)/tree", folders.map(\.path))
                let failed = Dictionary(tree.failed.map { ($0.at, $0.why) }) { $1 }
                for (index, it) in folders.enumerated() { await self.set([it], failed[index] == nil ? .done : .failed, failed[index]) }
            }
            if !files.isEmpty {
                let list = files.map { OnDevice(bytes: $0.bytes, changedAt: $0.changedAt?.formatted(.iso8601), path: $0.path) }
                let there: Compared = try await api.post("folders/\(folder)/compare", list)
                let same = Set(there.same), taken = Set(there.taken).filter { files[$0].ifExists == .newVersion }
                await self.set(same.map { files[$0] }, .same)
                await self.set(taken.map { files[$0] }, .asked)
                await self.set(files.indices.filter { !same.contains($0) && !taken.contains($0) }.map { files[$0] }, .ready)
            }
        }
    }

    private func sendBundle(_ all: [Upload]) async throws {
        try await orFail(all) { api in
            var (some, bytes, paths) = ([Upload](), 0, Set<String>())
            for it in all where !paths.contains(it.path) && (some.isEmpty || bytes + it.bytes <= Int(30e6 * self.fill)) {
                some.append(it)
                bytes += it.bytes
                paths.insert(it.path)
            }
            let (name, border) = ("\(UUID().uuidString).form", UUID().uuidString)
            let file = Upload.outbox.appending(path: name)
            do { try await writeForm(some, to: file, border: border) } catch let lost as LostFile {
                // The others go without it.
                return await self.set(some.filter { $0.id == lost.id }, .failed, explain(Trouble.unreadable))
            }
            var request = api.patient(minutes: 5).request(api.at("folders/\(some[0].folder)/files"), "POST")
            request.setValue("multipart/form-data; boundary=\(border)", forHTTPHeaderField: "Content-Type")
            await self.start(request, file, Parcel(batch: some[0].batch, ids: some.compactMap(\.id), made: name, bytes: file.size ?? bytes), some)
        }
    }

    /// A big one goes in pieces, with the open protocol tus 1.0.0. The server keeps what it has, so it goes on
    /// after a break, tomorrow too.
    private func sendBig(_ first: Upload) async throws {
        try await orFail([first]) { api in
            var upload = first
            if let address = upload.address {
                do {
                    let there: Progress = try await api.get("uploads/\(address)")
                    upload.arrived = there.bytesHere
                } catch Trouble.refused(let status, _) where status == 404 || status == 410 { upload.address = nil }
            }
            if upload.address == nil {
                let about = [("path", upload.path), ("ifExists", upload.ifExists.rawValue), ("changedAt", upload.changedAt?.formatted(.iso8601) ?? "")]
                var request = api.request(api.at("folders/\(upload.folder)/uploads"), "POST")
                request.setValue("1.0.0", forHTTPHeaderField: "Tus-Resumable")
                request.setValue("\(upload.bytes)", forHTTPHeaderField: "Upload-Length")
                request.setValue("application/offset+octet-stream", forHTTPHeaderField: "Content-Type")
                request.setValue(about.filter { !$1.isEmpty }.map { "\($0) \(Data($1.utf8).base64EncodedString())" }.joined(separator: ","), forHTTPHeaderField: "Upload-Metadata")
                let place = try await api.send(request).1.value(forHTTPHeaderField: "Location")
                guard let address = place?.split(separator: "/").last else { throw Trouble.strange }
                (upload.address, upload.arrived) = (String(address), 0)
            }
            await self.save(upload)
            guard let address = upload.address else { return }
            if upload.arrived >= upload.bytes { return await self.set([upload], .done) }
            guard upload.url.size == upload.bytes else { throw Trouble.unreadable }
            let id = upload.id ?? 0
            let takesSmall = self.store.setting(Bool.self, "smallPieces") == true || self.broke[id] == upload.arrived
            var count = min(takesSmall ? Self.small : Self.piece, upload.bytes - upload.arrived)
            var file = upload.url, made: String?
            if count < upload.bytes {
                let name = "\(UUID().uuidString).part"
                file = Upload.outbox.appending(path: name)
                do { try await writePart(of: upload, from: upload.arrived, count: count, to: file) } catch where isFull(error) && count > Self.small {
                    count = Self.small
                    try await writePart(of: upload, from: upload.arrived, count: count, to: file)
                }
                made = name
            }
            let parcel = Parcel(batch: upload.batch, ids: [id], isBig: true, made: made, bytes: count)
            var request = api.patient(minutes: 5).request(api.at("uploads/\(address)"), "PATCH")
            request.setValue("1.0.0", forHTTPHeaderField: "Tus-Resumable")
            request.setValue("\(upload.arrived)", forHTTPHeaderField: "Upload-Offset")
            request.setValue("application/offset+octet-stream", forHTTPHeaderField: "Content-Type")
            await self.start(request, file, parcel, [upload])
        }
    }

    private func start(_ request: URLRequest, _ file: URL, _ parcel: Parcel, _ some: [Upload]) async {
        var request = request
        if some[0].batch == .photos { request.allowsCellularAccess = !onlyWifiForPhotos() }
        await set(some, .sending)
        // Somebody may have cancelled it while it was made ready.
        let there = (try? await store.base.read { try Upload.filter(keys: parcel.ids).fetchCount($0) }) ?? 0
        guard there == parcel.ids.count else { return SendLine.drop(parcel) }
        for id in parcel.ids { running[id] = .now }
        line.start(request, file, parcel)
    }

    /// iOS says what came of something, maybe much later and after the app was started again for it.
    private func arrived(_ parcel: Parcel, _ result: Result<(Data, HTTPURLResponse), any Error>) {
        let began = parcel.ids.first.flatMap { running[$0] }
        for id in parcel.ids { running[id] = nil }
        if !isReady { landed.formUnion(parcel.ids) }
        landing += 1
        Task {
            defer { landing -= 1 }
            let some = (try? await store.base.read { try Upload.filter(keys: parcel.ids).order(Column("id")).fetchAll($0) }) ?? []
            // Somebody cancelled it meanwhile.
            guard !some.isEmpty else { return pump() }
            do {
                let (data, answer) = try result.get()
                if parcel.isBig {
                    var upload = some[0]
                    upload.arrived = answer.value(forHTTPHeaderField: "Upload-Offset").flatMap(Int.init) ?? upload.arrived + parcel.bytes
                    upload.step = upload.arrived >= upload.bytes ? .done : .ready
                    await save(upload)
                    if upload.step == .done { clean([upload]) }
                } else {
                    let outcomes: [Outcome] = try Api.read(data)
                    let byId = Dictionary(uniqueKeysWithValues: some.map { ($0.id ?? 0, $0) })
                    for (id, outcome) in zip(parcel.ids, outcomes) {
                        if let it = byId[id], let problem = outcome.problem { await set([it], .failed, problem) }
                    }
                    await set(zip(parcel.ids, outcomes).filter { $1.problem == nil }.compactMap { byId[$0.0] }, .done)
                    if let began { learn(parcel, Date.now.timeIntervalSince(began)) }
                }
                misses = 0
                now.isWaiting = false
            } catch where isCancelled(error) {
                // We ended it ourselves: somebody pauses, or it begins anew.
                if parcel.isBig { await stopped(some[0], parcel) } else { await set(some, .ready) }
            } catch Trouble.refused(413, _) where parcel.isBig && parcel.bytes > Self.small {
                store.set("smallPieces", true)
                await set(some, .ready)
            } catch {
                do { try await orFail(some) { _ in throw error } } catch {
                    await set(some, .ready)
                    fill = max(0.01, fill / 2)
                    return waitABit(error)
                }
            }
            await count()
            pump()
        }
    }

    /// The server keeps the part that got there. How much that is, it says at the next piece.
    private func stopped(_ one: Upload, _ parcel: Parcel) async {
        var one = one
        broke[one.id ?? 0] = one.arrived
        one.arrived += parcel.sent ?? 0
        one.step = .ready
        await save(one)
    }

    /// A bundle should take about two seconds: then the time left is right, and little is lost if it breaks.
    private func learn(_ parcel: Parcel, _ seconds: Double) {
        let isFull = Double(parcel.ids.count) >= 450 * fill || Double(parcel.bytes) >= 21e6 * fill
        let factor = min(max(2 / max(0.01, seconds), 0.3), 2)
        // One that was not full says nothing about a bigger one.
        if factor < 1 || isFull { fill = min(max(fill * factor, 0.01), 1) }
    }

    /// Other ones go on, whatever happens to these. What may work later is thrown on. That is also a 409: after
    /// a lost network iOS sends a piece again by itself, but the server may have kept half of it. The next try asks.
    private func orFail(_ some: [Upload], _ work: @escaping (Api) async throws -> Void) async throws {
        do {
            try await work(try api())
        } catch Trouble.unreadable {
            await set(some, .failed, explain(Trouble.unreadable))
        } catch let error where isFull(error) {
            await set(some, .failed, explain(Trouble.full))
        } catch let error as Trouble where error.isFinal && ![401, 409].contains(error.status) && error.status != nil {
            // There is no room for the others in this folder either.
            let why = explain(error)
            if error.status == 507 { try? await store.base.write { [folder = some[0].folder] in try $0.execute(sql: "update uploads set step = 'failed', why = ? where step in ('new', 'ready') and folder = ?", arguments: [why, folder]) } }
            await set(some, .failed, why)
            if [403, 404].contains(error.status), some[0].batch == .photos { onLostFolder(some[0].folder) }
        }
    }

    /// Without a connection it waits, however long that takes. The same thing can arrive twice that way,
    /// because only the answer was lost. The server notices that and saves it once.
    private func waitABit(_ error: any Error) {
        misses += 1
        if misses > 1 { now.isWaiting = true }
        if statusOf(error) == 401 { return }
        later?.cancel()
        later = Task {
            try? await Task.sleep(for: .seconds(min(1 << min(misses, 4), 10)))
            if !Task.isCancelled { pump() }
        }
    }

    // MARK: What somebody says about it

    /// What happens with those whose name is taken.
    func answer(_ how: IfExists) async {
        let some = (try? await store.base.read { try Upload.filter(Column("step") == Step.asked).fetchAll($0) }) ?? []
        if how == .skip {
            await set(some, .skipped)
        } else {
            try? await store.base.write { try $0.execute(sql: "update uploads set step = 'ready', ifExists = ? where step = 'asked'", arguments: [how.rawValue]) }
        }
        await count()
        pump()
    }

    func pause() {
        now.isPaused = true
        store.set("paused", true)
        Task { await line.end(.mine) }
    }

    /// Another network counts from now on, also for what waits in iOS already.
    func startAnew(_ batch: Batch) { Task { await line.end(batch) } }

    func goOn() {
        (now.isPaused, now.isWaiting) = (false, false)
        store.set("paused", nil as Bool?)
        pump()
    }

    /// What this device could not read before has no copy here. Of the photos, it is looked for again.
    func tryAgain() {
        Task {
            try? await store.base.write { try $0.execute(sql: """
                update uploads set step = 'new', why = null where step = 'failed' and file != '';
                delete from uploads where step = 'failed' and photo is not null;
                """) }
            await count()
            pump()
            onPhotosGone()
        }
    }

    /// What arrived completely stays there.
    func cancel(_ batch: Batch = .mine) async {
        if batch == .mine { adding?.cancel(); now.reading = nil }
        let some = (try? await store.base.read { try Upload.filter(Column("batch") == batch.rawValue).fetchAll($0) }) ?? []
        let ids = Set(some.compactMap(\.id))
        try? await store.base.write { try $0.execute(sql: "delete from uploads where batch = ?", arguments: [batch.rawValue]) }
        for task in await line.session.allTasks where SendLine.parcel(of: task)?.ids.contains(where: ids.contains) == true { task.cancel() }
        for it in some where it.address != nil && it.step != .done { try? await api().tell("DELETE", "uploads/\(it.address ?? "")") }
        for it in some where !it.file.isEmpty { try? FileManager.default.removeItem(at: it.url) }
        await count()
        try? await files.askNow()
    }

    func list() async -> [Upload] {
        (try? await store.base.read { db in
            try Upload.fetchAll(db, sql: """
                select * from uploads where batch = 'mine' and not (isFolder and step = 'done') order by
                case step when 'failed' then 0 when 'sending' then 1 when 'done' then 3 when 'same' then 3 when 'skipped' then 3 else 2 end,
                id limit 200
                """)
        }) ?? []
    }

    /// If all is over: what arrived is no news any more. What did not stays, it may be the only copy.
    func clearIfOver() async {
        guard now.isOver else { return }
        try? await store.base.write { try $0.execute(sql: "delete from uploads where batch = 'mine' and step in ('done', 'same', 'skipped')") }
        await count()
    }

    func forgetAll() async {
        adding?.cancel()
        later?.cancel()
        for task in await line.session.allTasks { task.cancel() }
        (now, photos, running) = (Going(), Going(), [:])
        clock?.cancel()
        clock = nil
        try? FileManager.default.removeItem(at: Upload.outbox)
    }

    // MARK: Writing it down

    private func set(_ some: [Upload], _ step: Step, _ why: String? = nil) async {
        let ids = some.compactMap(\.id)
        if ids.isEmpty { return }
        try? await store.base.write { db in
            for id in ids { try db.execute(sql: "update uploads set step = ?, why = ? where id = ?", arguments: [step, why, id]) }
        }
        if [.done, .same, .skipped].contains(step) { clean(some) }
    }

    private func save(_ upload: Upload) async { try? await store.base.write { try upload.update($0) } }

    /// Our copy is not needed any more.
    private func clean(_ some: [Upload]) {
        for it in some where !it.file.isEmpty { try? FileManager.default.removeItem(at: it.url) }
    }

    private struct Sum: Decodable, FetchableRecord { var batch: Batch, step: Step, files: Int, folders: Int, bytes: Int, arrived: Int }

    func count() async {
        guard let (sums, asked, name) = try? await store.base.read({ db in
            let sums = try Sum.fetchAll(db, sql: """
                select batch, step, sum(not isFolder or step = 'failed') files, sum(isFolder and step = 'done') folders,
                sum(bytes) bytes, sum(arrived) arrived from uploads group by batch, step
                """)
            let asked = try Upload.fetchAll(db, sql: "select * from uploads where step = 'asked' order by id limit 4")
            let first = try Upload.fetchAll(db, sql: "select * from uploads where batch = 'mine' and not isFolder limit 2")
            return (sums, asked.map(\.name), first.count == 1 ? first[0].name : nil)
        }) else { return }
        let onItsWay = line.sent.now
        let wasOver = photos.isOver
        for batch in [Batch.mine, .photos] {
            var new = batch == .mine ? now : photos
            let its = sums.filter { $0.batch == batch }
            func files(_ step: Step) -> Int { its.first { $0.step == step }?.files ?? 0 }
            (new.all, new.done, new.same) = (its.map(\.files).reduce(0, +), files(.done), files(.same))
            (new.skipped, new.failed, new.taken, new.takenNames) = (files(.skipped), files(.failed), files(.asked), asked)
            new.folders = its.map(\.folders).reduce(0, +)
            new.name = name
            new.bytes = its.filter { $0.step != .failed }.map(\.bytes).reduce(0, +)
            let there = its.map { [.done, .same, .skipped].contains($0.step) ? $0.bytes : $0.step == .failed ? 0 : $0.arrived }.reduce(0, +)
            let isSending = its.contains { $0.step == .sending }
            new.arrived = min(new.bytes, there + (isSending ? onItsWay : 0))
            if batch == .mine { if new != now { now = new } } else if new != photos { photos = new }
        }
        if photos.isOver, !wasOver { onPhotosGone() }
    }

    /// Counts what arrived, how fast it is and how long it still takes.
    private func watch() {
        guard clock == nil, !(now.isOver && photos.isOver), now.isShown || photos.isShown else { return }
        clock = Task {
            var meter = Meter()
            var turns = 0
            while !Task.isCancelled, isBusy {
                try? await Task.sleep(for: .milliseconds(500))
                await count()
                turns += 1
                if turns % 4 == 0, !files.isOffline { await line.endDead() }
                if turns % 2 == 0 {
                    let (speed, left) = meter.look(now, line.sent.all)
                    let isWaiting = misses > 1 || files.isOffline
                    (now.isWaiting, now.speed, now.secondsLeft) = isWaiting ? (true, nil, nil) : (false, speed, left)
                }
                // What arrived already shows in the folder.
                if turns % 6 == 0 { Task { try? await files.askNow() } }
            }
            (now.speed, now.secondsLeft) = (nil, nil)
            clock = nil
            try? await files.askNow()
        }
    }
}
