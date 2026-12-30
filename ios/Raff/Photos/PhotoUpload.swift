import BackgroundTasks
import GRDB
import Network
import Photos
import SwiftUI

/// What somebody chose. It stays on this device.
nonisolated struct PhotoChoice: Codable, Equatable, Sendable {
    /// Where they go. The ID stays the same when somebody gives the folder another name or moves it.
    struct Place: Codable, Equatable { var id: String, name: String }
    var isOn = false
    var onlyWifi = true
    /// The IDs of the albums. Without a choice it is everything in the library.
    var albums: Set<String>?
    /// Without one nothing goes: nobody chose it yet, or it is gone.
    var folder: Place?
}

nonisolated struct Album: Identifiable, Sendable {
    let id: String, name: String, count: Int
    let cover: String?
    var isAll = false
}

/// Photos and films go to the server by themselves, each of them once.
@Observable final class PhotoUpload: NSObject {
    private(set) var choice: PhotoChoice
    /// Those that are found and not yet on their way.
    private(set) var left = 0
    /// Those that arrived, without the ones that did a moment ago.
    private var sent = 0
    private(set) var maySee = PhotoUpload.isAllowed
    /// Nothing until somebody asked for them and iOS answered.
    private(set) var albums: [Album]?
    /// The library is another one than before, or Raff sees more or less of it.
    private(set) var changes = 0
    @ObservationIgnored private let store: Store
    @ObservationIgnored private let uploads: Uploads
    @ObservationIgnored private var looking: Task<Void, Never>?
    @ObservationIgnored private var looksAgain = false
    @ObservationIgnored private var isWatching = false
    @ObservationIgnored private let network = NWPathMonitor()
    /// Nothing until iOS said it.
    private var isMobile: Bool?

    /// So many lie in the outbox at once. More would fill the iPhone with copies, but iOS lets an app that sleeps
    /// make new ones only now and then.
    private var most: Int { UIApplication.shared.applicationState == .background ? 100 : 12 }
    nonisolated static let task = "app.raffdrive.photos"
    private static var isAllowed: Bool { PHPhotoLibrary.authorizationStatus(for: .readWrite) == .authorized || PHPhotoLibrary.authorizationStatus(for: .readWrite) == .limited }

    /// Somebody chose a few of them in the question of iOS. All others stay unseen.
    var seesSome: Bool { PHPhotoLibrary.authorizationStatus(for: .readWrite) == .limited }
    var wasAsked: Bool { PHPhotoLibrary.authorizationStatus(for: .readWrite) != .notDetermined }

    init(_ store: Store, _ uploads: Uploads) {
        (self.store, self.uploads) = (store, uploads)
        choice = store.setting(PhotoChoice.self, "photos") ?? PhotoChoice()
        super.init()
        uploads.onlyWifiForPhotos = { [weak self] in self?.choice.onlyWifi ?? true }
        uploads.onLostFolder = { [weak self] in self?.lostFolder($0) }
        uploads.onPhotosGone = { [weak self] in self?.look() }
        network.pathUpdateHandler = { [weak self] path in
            let isMobile = path.isExpensive
            Task { @MainActor in
                guard let self else { return }
                guard self.isMobile != isMobile else { return }
                self.isMobile = isMobile
                if !isMobile { self.look(afresh: true) }
            }
        }
        network.start(queue: .main)
    }

    // MARK: What there is to say

    var waiting: Int { left + uploads.photos.all - uploads.photos.finished }
    var done: Int { sent + uploads.photos.done + uploads.photos.same }
    var isWaitingForWifi: Bool { choice.onlyWifi && isMobile == true && waiting > 0 }

    /// One line, for the list of all places.
    var about: String {
        if !choice.isOn { return t("photos_off") }
        if !maySee { return t("photos_not_allowed") }
        if choice.folder == nil { return t("photos_need_folder") }
        if uploads.photos.failed > 0 { return t("upload_failed", uploads.photos.failed) }
        return waiting > 0 ? t(isWaitingForWifi ? "photos_waiting_wifi" : "photos_waiting", waiting) : t("photos_all_done")
    }

    // MARK: What somebody chooses

    func allow() async -> Bool {
        _ = await PHPhotoLibrary.requestAuthorization(for: .readWrite)
        maySee = Self.isAllowed
        changes += 1
        return maySee
    }

    func change(_ how: (inout PhotoChoice) -> Void) {
        let before = choice
        how(&choice)
        guard choice != before else { return }
        store.set("photos", choice)
        let old = looking
        old?.cancel()
        Task {
            // One that is being copied right now still belongs to the old choice.
            await old?.value
            if choice.isOn != before.isOn || choice.albums != before.albums || choice.folder?.id != before.folder?.id {
                // Those that did not go yet are found again, if they are still wanted.
                try? await store.base.write {
                    try $0.execute(sql: "delete from photos where id in (select photo from uploads where batch = 'photos' and step not in ('done', 'same'))")
                }
                await uploads.cancel(.photos)
            } else if choice.onlyWifi != before.onlyWifi { uploads.startAnew(.photos) }
            look(afresh: true)
        }
    }

    /// The server does not take anything for this folder any more. The photos wait until there is another one.
    private func lostFolder(_ id: String) { if choice.folder?.id == id { change { $0.folder = nil } } }

    func readAlbums() async {
        maySee = Self.isAllowed
        guard maySee else { return }
        watch()
        let turn = changes
        let new = await Self.allAlbums()
        if turn == changes { albums = new }
    }

    @concurrent private nonisolated static func allAlbums() async -> [Album] {
        let how = PHFetchOptions()
        how.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: false)]
        // Right after somebody allowed it, iOS does not know the album with everything yet. The photos are there already.
        let everything = PHAsset.fetchAssets(with: how)
        let library = PHAssetCollection.fetchAssetCollections(with: .smartAlbum, subtype: .smartAlbumUserLibrary, options: nil).firstObject
        var all = [Album(
            id: "all", name: library?.localizedTitle ?? t("add_photos"), count: everything.count, cover: everything.firstObject?.localIdentifier, isAll: true)]
        func add(_ some: PHFetchResult<PHAssetCollection>) {
            some.enumerateObjects { album, _, _ in
                let photos = PHAsset.fetchAssets(in: album, options: how)
                guard photos.count > 0 else { return }
                all.append(Album(id: album.localIdentifier, name: album.localizedTitle ?? "", count: photos.count, cover: photos.firstObject?.localIdentifier))
            }
        }
        for kind in [PHAssetCollectionSubtype.smartAlbumVideos, .smartAlbumScreenshots, .smartAlbumSelfPortraits, .smartAlbumFavorites] {
            add(PHAssetCollection.fetchAssetCollections(with: .smartAlbum, subtype: kind, options: nil))
        }
        add(PHAssetCollection.fetchAssetCollections(with: .album, subtype: .any, options: nil))
        return all
    }

    // MARK: Looking for new ones

    /// Is there a new one? Then it goes as soon as there is a network for it. `afresh` also tries those again
    /// that could not be read, because iCloud did not answer for example.
    func look(afresh: Bool = false) {
        if looking != nil { looksAgain = true; return }
        looking = Task {
            if afresh { try? await store.base.write { try $0.execute(sql: "delete from uploads where batch = 'photos' and step = 'failed' and file = ''") } }
            do { try await find() } catch { if !isCancelled(error) { NSLog("%@", "Raff cannot look for photos: \(error)") } }
            looking = nil
            if looksAgain, !Task.isCancelled { looksAgain = false; look() }
        }
    }

    private func find() async throws {
        maySee = Self.isAllowed
        guard choice.isOn, maySee, let folder = choice.folder, raff.login.key != nil else { return }
        watch()
        // What arrived is written down as a photo that went. Its line is not needed any more.
        try await store.base.write { try $0.execute(sql: "delete from uploads where batch = 'photos' and step in ('done', 'same', 'skipped')") }
        let new = try await newOnes(choice.albums)
        await uploads.count()
        (left, sent) = (new.left.count, new.sent)
        // On mobile data nothing would go, and a photo that lies in iCloud would come over it.
        if choice.onlyWifi, isMobile != false { return }
        // Those that did not work still lie here. With too many of them there is no point in more.
        let there = uploads.photos
        var room = most - (there.all - there.finished + there.failed)
        var space = 2 << 30 - (there.bytes - there.arrived)
        for id in new.left where room > 0 && space > 0 {
            let grace = Grace()
            defer { grace.end() }
            try Task.checkCancellation()
            let some: [Upload]
            do {
                some = try await export(id, to: folder.id)
            } catch {
                // The others can still go. Somebody sees this one among those that did not work.
                room -= 1
                await uploads.put([Upload(batch: .photos, file: "", folder: folder.id, path: t("photos"), step: .failed, why: isFull(error) ? explain(Trouble.full) : error.localizedDescription, photo: id)])
                left -= 1
                if isFull(error) { return }
                continue
            }
            // Somebody chose something else while it was copied.
            guard !Task.isCancelled, choice.isOn, choice.folder?.id == folder.id else { return some.forEach { try? FileManager.default.removeItem(at: $0.url) } }
            if !some.isEmpty { room -= 1 }
            space -= some.map(\.bytes).reduce(0, +)
            // Both or none of them: then none is forgotten and none goes twice, whatever happens now.
            let isThere = await uploads.put(some) { try $0.execute(sql: "insert or replace into photos values (?, ?)", arguments: [id, Date.now.timeIntervalSince1970]) }
            guard isThere else { return some.forEach { try? FileManager.default.removeItem(at: $0.url) } }
            left -= 1
        }
    }

    @concurrent private nonisolated func newOnes(_ albums: Set<String>?) async throws -> (left: [String], sent: Int) {
        let (gone, going) = try await store.base.read { db in
            (try String.fetchSet(db, sql: "select id from photos"), try String.fetchSet(db, sql: "select photo from uploads where photo is not null"))
        }
        let how = PHFetchOptions()
        how.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: false)]
        var seen: Set<String> = [], left: [String] = [], sent = 0
        func take(_ photos: PHFetchResult<PHAsset>) {
            photos.enumerateObjects { photo, _, _ in
                let id = photo.localIdentifier
                guard seen.insert(id).inserted, !going.contains(id) else { return }
                if gone.contains(id) { sent += 1 } else { left.append(id) }
            }
        }
        if let albums {
            PHAssetCollection.fetchAssetCollections(withLocalIdentifiers: Array(albums), options: nil)
                .enumerateObjects { album, _, _ in take(PHAsset.fetchAssets(in: album, options: how)) }
        } else { take(PHAsset.fetchAssets(with: how)) }
        return (left, sent)
    }

    /// Copies in the outbox, as somebody sees the photo: with what they changed. A Live Photo also has a short
    /// film, and some cameras add a raw picture. Nothing if the photo is gone meanwhile.
    @concurrent private nonisolated func export(_ id: String, to folder: String) async throws -> [Upload] {
        guard let photo = PHAsset.fetchAssets(withLocalIdentifiers: [id], options: nil).firstObject else { return [] }
        let all = PHAssetResource.assetResources(for: photo)
        // Of each of these, the first one that there is.
        let parts: [[PHAssetResourceType]] = photo.mediaType == .video
            ? [[.fullSizeVideo, .video]] : [[.fullSizePhoto, .photo], [.fullSizePairedVideo, .pairedVideo], [.alternatePhoto]]
        // A changed photo is called "FullSizeRender.jpg". Its own name says more, with the ending that it has now.
        let shown = all.first { $0.type == .photo || $0.type == .video }?.originalFilename
        let day = photo.creationDate ?? photo.modificationDate ?? .now
        let month = day.formatted(.verbatim("\(year: .defaultDigits)/\(month: .twoDigits)", timeZone: .current, calendar: Calendar(identifier: .gregorian)))
        let how = PHAssetResourceRequestOptions()
        how.isNetworkAccessAllowed = true
        try FileManager.default.makeOwn(Upload.outbox)
        var some: [Upload] = []
        for its in parts.compactMap({ kinds in kinds.lazy.compactMap { kind in all.first { $0.type == kind } }.first }) {
            let name = UUID().uuidString
            let end = Upload.outbox.appending(path: name)
            do {
                try await PHAssetResourceManager.default().writeData(for: its, toFile: end, options: how)
            } catch {
                for file in some.map(\.url) + [end] { try? FileManager.default.removeItem(at: file) }
                throw error
            }
            FileManager.default.staysReadable(end)
            let title = split(shown ?? its.originalFilename).name + split(its.originalFilename).ending
            some.append(Upload(
                batch: .photos, file: name, folder: folder, path: "\(month)/\(title.replacing("/", with: "_"))", bytes: end.size ?? 0, changedAt: day,
                // Cameras begin again at 1, and nobody is there to ask.
                ifExists: .keepBoth, photo: id))
        }
        return some
    }

    // MARK: While nobody looks at the app

    /// iOS wants to know this before the app has started.
    func register() {
        for task in [Self.task, "\(Self.task).look"] {
            BGTaskScheduler.shared.register(forTaskWithIdentifier: task, using: .main) { task in
                MainActor.assumeIsolated { self.wake(task) }
            }
        }
    }

    private func wake(_ task: BGTask) {
        plan()
        // Only this function and what it starts use it, and all of that is on the main actor.
        nonisolated(unsafe) let task = task
        let work = Task {
            // Each turn copies a few of them, and the next ones follow when those are gone. iOS sends them, also after this.
            look(afresh: true)
            await uploads.revive()
            repeat {
                await looking?.value
                if left > 0 { try? await Task.sleep(for: .seconds(2)) }
            } while left > 0 && !Task.isCancelled && !(choice.onlyWifi && isMobile == true)
            if !Task.isCancelled { task.setTaskCompleted(success: left == 0) }
        }
        task.expirationHandler = {
            Task { @MainActor in
                if work.isCancelled { return }
                work.cancel()
                self.looking?.cancel()
                task.setTaskCompleted(success: false)
            }
        }
    }

    /// iOS decides when: most often at night, while the iPhone charges.
    func plan() {
        guard choice.isOn || uploads.isBusy else { return BGTaskScheduler.shared.cancelAllTaskRequests() }
        let long = BGProcessingTaskRequest(identifier: Self.task)
        long.requiresNetworkConnectivity = true
        try? BGTaskScheduler.shared.submit(long)
        let short = BGAppRefreshTaskRequest(identifier: "\(Self.task).look")
        short.earliestBeginDate = .now + 15 * 60
        try? BGTaskScheduler.shared.submit(short)
    }

    private func watch() {
        if isWatching { return }
        isWatching = true
        PHPhotoLibrary.shared().register(self)
    }

    func forgetAll() {
        looking?.cancel()
        BGTaskScheduler.shared.cancelAllTaskRequests()
        (choice, left, sent, albums) = (PhotoChoice(), 0, 0, nil)
    }
}

extension PhotoUpload: PHPhotoLibraryChangeObserver {
    /// Somebody took one while the app is open.
    nonisolated func photoLibraryDidChange(_ change: PHChange) {
        Task { @MainActor in
            self.changes += 1
            self.look()
        }
    }
}
