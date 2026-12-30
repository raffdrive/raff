@preconcurrency import FileProvider
import Foundation
import os

/// Raff in the Files app, and in every app that lets somebody open or save a file. iOS keeps the copies and shows
/// them. It only asks us for what it does not know, and tells us what somebody did.
final class FilesApp: NSObject, NSFileProviderReplicatedExtension {
    private let manager: NSFileProviderManager?

    init(domain: NSFileProviderDomain) { manager = NSFileProviderManager(for: domain) }

    func invalidate() {}

    /// Another app can still remember a file from before the lock, or of whoever was logged in before.
    static func api() throws -> Api {
        guard let open = Common.filesApp, open.account == Common.account?.id else { throw Trouble.notLoggedIn }
        return try Common.api()
    }

    /// iOS puts aside what did not reach the server, until we say that it is back.
    private static let isAway = OSAllocatedUnfairLock(initialState: true)
    static func missed() { isAway.withLock { $0 = true } }
    static func reached(_ manager: NSFileProviderManager?) {
        guard isAway.withLock({ was in defer { was = false }; return was }) else { return }
        manager?.signalErrorResolved(NSFileProviderError(.serverUnreachable)) { _ in }
    }

    static func mayRead() throws { if Common.filesApp?.isClosing != false { throw Trouble.notLoggedIn } }

    func enumerator(for container: NSFileProviderItemIdentifier, request: NSFileProviderRequest) throws -> any NSFileProviderEnumerator {
        do { try Self.mayRead() } catch { throw forApple(error) }
        switch container {
        case .workingSet: return Everything(manager)
        case .trashContainer: throw CocoaError(.featureUnsupported)
        default: return InFolder(container, manager)
        }
    }

    func item(
        for id: NSFileProviderItemIdentifier, request: NSFileProviderRequest, completionHandler: @escaping (NSFileProviderItem?, (any Error)?) -> Void
    ) -> Foundation.Progress {
        answer { try await find(id) } then: { (it: Thing?, error) in completionHandler(it, error) }
    }

    func fetchContents(
        for id: NSFileProviderItemIdentifier, version: NSFileProviderItemVersion?, request: NSFileProviderRequest,
        completionHandler: @escaping (URL?, NSFileProviderItem?, (any Error)?) -> Void
    ) -> Foundation.Progress {
        answer { [manager] tell in
            try Self.mayRead()
            let thing = try await find(id)
            let api = try Self.api()
            let file = try await download(api.request(api.at("files/\(id.rawValue)/content", ["version": thing.version])), tell)
            // From here iOS can take it without a second copy.
            guard let place = try manager?.temporaryDirectoryURL().appending(path: UUID().uuidString) else { return (file, thing) }
            try FileManager.default.moveItem(at: file, to: place)
            return (place, thing)
        } then: { (it: (file: URL, thing: Thing)?, error) in completionHandler(it?.file, it?.thing, error) }
    }

    func createItem(
        basedOn template: NSFileProviderItem, fields: NSFileProviderItemFields, contents: URL?, options: NSFileProviderCreateItemOptions = [],
        request: NSFileProviderRequest, completionHandler: @escaping (NSFileProviderItem?, NSFileProviderItemFields, Bool, (any Error)?) -> Void
    ) -> Foundation.Progress {
        let (name, folder, day) = (template.filename, template.parentItemIdentifier, template.contentModificationDate ?? nil)
        let isFolder = template.contentType.map { $0.conforms(to: .directory) } ?? false
        let isAgain = options.contains(.mayAlreadyExist)
        let line = Common.coming(template.itemIdentifier.rawValue)
        try? FileManager.default.createDirectory(at: Common.coming, withIntermediateDirectories: true)
        try? Data().write(to: line)
        return answer { tell in
            // The top is only a list of places.
            guard Thing.isReal(folder) else { throw CocoaError(.fileWriteNoPermission) }
            if isFolder {
                do {
                    let new: Added = try await Self.api().post("folders/\(folder.rawValue)/folders", NewFolder(name: name))
                    return try await find(.init(new.id))
                } catch Trouble.refused(status: 409, let why) {
                    guard let there = try await InFolder.look(for: name, in: folder) else { throw Trouble.refused(status: 409, why: why) }
                    if isAgain, there.isFolder { return there }
                    throw NSError.fileProviderErrorForCollision(with: there)
                }
            }
            // Shortcuts to other places mean nothing on the server.
            guard let contents else { throw CocoaError(.featureUnsupported) }
            return try await find(.init(send(contents, name, day, .keepBoth, to: folder.rawValue, tell)))
        } then: { (it: Thing?, error) in
            if it != nil { try? FileManager.default.removeItem(at: line) }
            completionHandler(it, [], false, error)
        }
    }

    func modifyItem(
        _ item: NSFileProviderItem, baseVersion: NSFileProviderItemVersion, changedFields: NSFileProviderItemFields, contents: URL?,
        options: NSFileProviderModifyItemOptions = [], request: NSFileProviderRequest,
        completionHandler: @escaping (NSFileProviderItem?, NSFileProviderItemFields, Bool, (any Error)?) -> Void
    ) -> Foundation.Progress {
        let (id, name, folder, day) = (item.itemIdentifier, item.filename, item.parentItemIdentifier, item.contentModificationDate ?? nil)
        return answer { tell in
            var now = try await find(id)
            var isOld = false
            if changedFields.contains(.contents), let contents {
                isOld = try await save(contents, day, as: now, after: baseVersion.contentVersion, tell)
                now = try await find(id)
            }
            let new = NewPlace(
                folder: changedFields.contains(.parentItemIdentifier) && folder != now.parentItemIdentifier ? folder.rawValue : nil,
                name: changedFields.contains(.filename) && name != now.filename ? name : nil)
            if new.folder != nil || new.name != nil {
                guard new.folder == nil || Thing.isReal(folder) else { throw CocoaError(.fileWriteNoPermission) }
                do { try await Self.api().patient().tell("PATCH", "items/\(id.rawValue)", new) } catch Trouble.refused(status: 409, let why) {
                    // Then iOS gives it another name by itself.
                    guard let there = try await InFolder.look(for: name, in: folder) else { throw Trouble.refused(status: 409, why: why) }
                    throw NSError.fileProviderErrorForCollision(with: there)
                }
                now = try await find(id)
            }
            return (now, isOld)
        } then: { (it: (thing: Thing, isOld: Bool)?, error) in completionHandler(it?.thing, [], it?.isOld ?? false, error) }
    }

    /// It goes into the bin of Raff, so nothing is lost.
    func deleteItem(
        identifier id: NSFileProviderItemIdentifier, baseVersion: NSFileProviderItemVersion, options: NSFileProviderDeleteItemOptions = [],
        request: NSFileProviderRequest, completionHandler: @escaping ((any Error)?) -> Void
    ) -> Foundation.Progress {
        answer {
            do { try await Self.api().patient().tell("DELETE", "items/\(id.rawValue)") } catch Trouble.refused(status: 404, _) {
            } catch Trouble.refused(status: 403, _) {
                // Then iOS brings it back.
                throw try await NSError.fileProviderErrorForRejectedDeletion(of: find(id))
            }
        } then: { (_: Void?, error) in completionHandler(error) }
    }
}

/// What another app wrote into a file becomes its newest version. If somebody else saved it meanwhile, both stay:
/// then the new one lies beside it, and iOS has to bring theirs. That is what true means.
private func save(
    _ contents: URL, _ day: Date?, as now: Thing, after version: Data, _ tell: @escaping @MainActor @Sendable (Double) -> Void
) async throws -> Bool {
    let isOld = now.itemVersion.contentVersion != version
    if let folder = now.folder {
        do {
            _ = try await send(contents, now.name, day, isOld ? .keepBoth : .newVersion, to: folder, tell)
            return isOld
        } catch Trouble.refused(status: 403, _) {} // They may change the file, but not the folder.
    }
    // Where they may add nothing, a second one can only go to their own files.
    if isOld, let mine = Common.account?.folder {
        _ = try await send(contents, now.name, day, .keepBoth, to: mine, tell)
        return true
    }
    guard let version = now.version, contents.size ?? 0 <= Thing.mostAlone else { throw CocoaError(.fileWriteNoPermission) }
    let api = try FilesApp.api()
    var request = api.request(api.at("files/\(now.itemIdentifier.rawValue)/content", ["version": version]), "PUT")
    request.setValue("application/octet-stream", forHTTPHeaderField: "Content-Type")
    request.httpBody = try Data(contentsOf: contents)
    _ = try await api.send(request)
    return false
}

/// Sends it, and gives the ID it has on the server. iOS can stop us in the middle and begin again, so the address
/// of a big one is written down.
private func send(
    _ contents: URL, _ name: String, _ day: Date?, _ ifExists: IfExists, to folder: String, _ tell: @escaping @MainActor @Sendable (Double) -> Void
) async throws -> String {
    let coming = Coming(path: name, bytes: contents.size ?? 0, changedAt: day, ifExists: ifExists)
    let place = "sending \(folder) \(ifExists.rawValue) \(coming.bytes) \(day?.timeIntervalSince1970 ?? 0) \(name)"
    let known = UserDefaults.standard.string(forKey: place)
    let id = try await FilesApp.api().patient(minutes: 5).send(contents, coming, to: folder, goOnAt: known, tell) { address in
        UserDefaults.standard.set(address, forKey: place)
    }
    UserDefaults.standard.removeObject(forKey: place)
    return id
}

/// One file or folder, or one of the places at the top.
private func find(_ id: NSFileProviderItemIdentifier) async throws -> Thing {
    if id == .rootContainer { return .top }
    if id == Thing.shared.itemIdentifier { return .shared }
    if id == .trashContainer { throw NSFileProviderError(.noSuchItem) }
    let api = try FilesApp.api()
    do { return Thing(try await api.get("items/\(id.rawValue)") as Found) } catch Trouble.refused(status: 404, let why) {
        // The top folder of a drive is no line in any list.
        if let place = try await Thing.places().first(where: { $0.itemIdentifier == id }) { return place }
        throw Trouble.refused(status: 404, why: why)
    }
}

/// iOS asks on any thread, wants the answer through a function, and can change its mind.
func answer<T: Sendable>(
    _ work: @escaping @Sendable (@escaping @MainActor @Sendable (Double) -> Void) async throws -> T, then done: @escaping (T?, (any Error)?) -> Void
) -> Foundation.Progress {
    let progress = Foundation.Progress(totalUnitCount: 1000)
    let done = Lent(done)
    let task = Task {
        do {
            let result = try await work { progress.completedUnitCount = Int64($0 * 990) }
            progress.completedUnitCount = 1000
            done.it(result, nil)
        } catch { done.it(nil, forApple(error)) }
    }
    progress.cancellationHandler = { task.cancel() }
    return progress
}

func answer<T: Sendable>(_ work: @escaping @Sendable () async throws -> T, then done: @escaping (T?, (any Error)?) -> Void) -> Foundation.Progress {
    answer({ _ in try await work() }, then: done)
}

/// What iOS gave us to answer with. It takes an answer on any thread.
struct Lent<T>: @unchecked Sendable {
    let it: T
    init(_ it: T) { self.it = it }
}

private func notReached() -> NSFileProviderError {
    FilesApp.missed()
    return NSFileProviderError(.serverUnreachable)
}

/// iOS understands only its own kinds of trouble. With some of them it tries again by itself.
func forApple(_ error: any Error) -> any Error {
    switch error {
    case Trouble.notLoggedIn: return NSFileProviderError(.notAuthenticated)
    case let error as Trouble:
        switch error.status {
        case 401: return NSFileProviderError(.notAuthenticated)
        case 403: return CocoaError(.fileWriteNoPermission, userInfo: [NSLocalizedDescriptionKey: explain(error)])
        case 404, 410: return NSFileProviderError(.noSuchItem)
        case 507: return NSFileProviderError(.insufficientQuota)
        default: return error.isFinal ? CocoaError(.fileWriteUnknown, userInfo: [NSLocalizedDescriptionKey: explain(error)]) : notReached()
        }
    case let error where isCancelled(error): return CocoaError(.userCancelled)
    case is URLError: return notReached()
    case let error where isFull(error): return CocoaError(.fileWriteOutOfSpace)
    default: return error
    }
}
