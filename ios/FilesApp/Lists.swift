@preconcurrency import FileProvider
import Foundation

/// What is in one folder. iOS asks whenever somebody opens it, and always gets all of it: so it hears at once what
/// is new, and what is gone.
final class InFolder: NSObject, NSFileProviderEnumerator {
    private let container: NSFileProviderItemIdentifier
    /// iOS keeps us for as long as somebody looks at the folder, but asks only once. So we tell it to look again.
    private let watch: Task<Void, Never>

    init(_ container: NSFileProviderItemIdentifier, _ manager: NSFileProviderManager?) {
        self.container = container
        let manager = Lent(manager)
        watch = Task {
            while !Task.isCancelled {
                try? await manager.it?.signalEnumerator(for: .workingSet)
                try? await Task.sleep(for: .seconds(10))
            }
        }
    }

    deinit { watch.cancel() }
    func invalidate() { watch.cancel() }

    func enumerateItems(for observer: any NSFileProviderEnumerationObserver, startingAt page: NSFileProviderPage) {
        let (observer, container) = (Lent(observer), container)
        // The first page has a name that iOS made up.
        let isFirst = page == NSFileProviderPage.initialPageSortedByName as NSFileProviderPage || page == NSFileProviderPage.initialPageSortedByDate as NSFileProviderPage
        let after = isFirst ? nil : String(data: page.rawValue, encoding: .utf8)
        Task {
            do {
                let part = try await InFolder.part(of: container, after: after)
                observer.it.didEnumerate(part.things)
                observer.it.finishEnumerating(upTo: part.next.map { NSFileProviderPage(Data($0.utf8)) })
            } catch { observer.it.finishEnumeratingWithError(forApple(error)) }
        }
    }

    static func part(of container: NSFileProviderItemIdentifier, after: String?) async throws -> (things: [Thing], next: String?) {
        if container == .rootContainer { return (try await Thing.places(), nil) }
        if container == Thing.shared.itemIdentifier {
            let found: [Found] = try await FilesApp.api().get("shared")
            // What lies in another folder that they see is there, and nothing can be in two places.
            return (found.filter { $0.folder == nil }.map(Thing.init), nil)
        }
        let id = container.rawValue
        let part: Folder = try await FilesApp.api().get("folders/\(id)", ["after": after, "most": "500"])
        return (part.items.map { Thing($0, in: id, level: part.level) }, part.next)
    }

    /// Something with this name.
    static func look(for name: String, in folder: NSFileProviderItemIdentifier) async throws -> Thing? {
        var after: String?
        repeat {
            let (things, next) = try await part(of: folder, after: after)
            if let there = things.first(where: { $0.filename == name }) { return there }
            after = next
        } while after != nil
        return nil
    }
}

/// Everything that iOS has a copy of, and what changed since it asked last.
final class Everything: NSObject, NSFileProviderEnumerator {
    private let manager: NSFileProviderManager?
    init(_ manager: NSFileProviderManager?) { self.manager = manager }

    func invalidate() {}

    /// Only at the beginning, and when so much changed that it has to begin again.
    func enumerateItems(for observer: any NSFileProviderEnumerationObserver, startingAt page: NSFileProviderPage) {
        let (observer, manager) = (Lent(observer), Lent(manager))
        Task {
            do {
                observer.it.didEnumerate(try await Thing.places())
                for folder in await openedFolders(manager.it) {
                    var after: String?
                    repeat {
                        do {
                            let (things, next) = try await InFolder.part(of: folder, after: after)
                            observer.it.didEnumerate(things)
                            after = next
                        } catch Trouble.refused(let status, _) where [403, 404].contains(status) { after = nil }
                    } while after != nil
                }
                observer.it.finishEnumerating(upTo: nil)
            } catch { observer.it.finishEnumeratingWithError(forApple(error)) }
        }
    }

    func enumerateChanges(for observer: any NSFileProviderChangeObserver, from anchor: NSFileProviderSyncAnchor) {
        let (observer, manager) = (Lent(observer), Lent(manager))
        Task {
            do {
                let news: Changes = try await FilesApp.api().get("changes", ["after": String(data: anchor.rawValue, encoding: .utf8)])
                FilesApp.reached(manager.it)
                if news.startAgain { throw NSFileProviderError(.syncAnchorExpired) }
                let here = Set(news.items.map(\.id))
                let gone = Set(news.changes.map(\.item)).subtracting(here)
                // The top folder of a drive has no name there.
                let tops = news.items.contains(where: \.name.isEmpty) ? try await Thing.places() : []
                let new = tops + news.items.filter { !$0.name.isEmpty }.map(Thing.init)
                if !new.isEmpty { observer.it.didUpdate(new) }
                if !gone.isEmpty { observer.it.didDeleteItems(withIdentifiers: gone.map { .init($0) }) }
                observer.it.finishEnumeratingChanges(upTo: NSFileProviderSyncAnchor(Data(news.next.utf8)), moreComing: news.hasMore)
            } catch { observer.it.finishEnumeratingWithError(forApple(error)) }
        }
    }

    func currentSyncAnchor(completionHandler: @escaping (NSFileProviderSyncAnchor?) -> Void) {
        let done = Lent(completionHandler)
        Task {
            let now: Changes? = try? await FilesApp.api().get("changes")
            done.it(now.map { NSFileProviderSyncAnchor(Data($0.next.utf8)) })
        }
    }
}

/// The folders that somebody opened already. iOS has a list of them.
private func openedFolders(_ manager: NSFileProviderManager?) async -> [NSFileProviderItemIdentifier] {
    guard let manager else { return [] }
    let all = await AllOf.items(manager.enumeratorForMaterializedItems())
    return all.filter { $0.contentType?.conforms(to: .directory) == true && $0.itemIdentifier != .rootContainer }.map(\.itemIdentifier)
}
