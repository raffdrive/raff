@preconcurrency import FileProvider

/// Raff as a place in the Files app of the iPhone. What happens in there is in `ios/FilesApp`.
enum FilesDoor {
    private static var turn: Task<Void, Never>?

    /// It is there for whoever is logged in, but not behind the lock of the app.
    static func set() {
        let account = raff.login.account
        let new = raff.choices.now.isLocked ? nil : account.map(door)
        let before = turn
        turn = Task {
            await before?.value
            let there = (try? await NSFileProviderManager.domains()) ?? []
            for old in there where old.identifier != new?.identifier {
                if let account, old.identifier.rawValue == account.id {
                    // iOS throws away what is not up yet. So it closes only when nothing waits, or else the next time.
                    Common.set("files app", Common.FilesApp(account: account.id, isClosing: true))
                    if await !isDone(old) { continue }
                }
                Common.set("files app", nil as Common.FilesApp?)
                try? await NSFileProviderManager.remove(old)
                try? FileManager.default.removeItem(at: Common.coming)
            }
            guard let new, let account else { return }
            Common.set("files app", Common.FilesApp(account: account.id))
            if !there.contains(where: { $0.identifier == new.identifier && $0.displayName == new.displayName }) {
                do { try await NSFileProviderManager.add(new) } catch { NSLog("%@", "Raff is not in the Files app: \(error)") }
            }
        }
    }

    private static func door(_ account: Account) -> NSFileProviderDomain { NSFileProviderDomain(identifier: .init(account.id), displayName: account.name) }

    /// What another app saved a moment ago gets a little time to go up.
    private static func isDone(_ door: NSFileProviderDomain) async -> Bool {
        for _ in 0..<10 {
            if await waiting(in: door) == 0 { return true }
            try? await Task.sleep(for: .seconds(1))
        }
        return false
    }

    /// So many files of other apps are not on the server yet.
    static func waiting() async -> Int {
        guard let account = raff.login.account else { return 0 }
        return await waiting(in: door(account))
    }

    private static func waiting(in door: NSFileProviderDomain) async -> Int {
        guard let manager = NSFileProviderManager(for: door) else { return 0 }
        var new = 0
        for line in (try? FileManager.default.contentsOfDirectory(at: Common.coming, includingPropertiesForKeys: nil)) ?? [] {
            guard let id = line.lastPathComponent.removingPercentEncoding else { continue }
            do { _ = try await manager.getUserVisibleURL(for: .init(id)) } catch NSFileProviderError.noSuchItem {
                // Somebody deleted it again.
                try? FileManager.default.removeItem(at: line)
                continue
            } catch {}
            new += 1
        }
        return await AllOf.items(manager.enumeratorForPendingItems()).count + new
    }

    private static var manager: NSFileProviderManager? {
        guard !raff.choices.now.isLocked, let account = raff.login.account else { return nil }
        return NSFileProviderManager(for: door(account))
    }

    static func tellNew() { manager?.signalEnumerator(for: .workingSet) { _ in } }

    /// iOS puts aside what did not work, until somebody says that it may work now.
    static func tryAgain() {
        for why in [NSFileProviderError.Code.notAuthenticated, .serverUnreachable, .insufficientQuota] {
            manager?.signalErrorResolved(NSFileProviderError(why)) { _ in }
        }
    }
}
