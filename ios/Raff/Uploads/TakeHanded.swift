import Foundation

extension Uploads {
    /// What came through the share menu and is not on the server yet goes on here, where everybody can see it.
    func takeHanded() async {
        if isTaking { return }
        isTaking = true
        defer { isTaking = false }
        homes: for home in Handed.homes {
            guard let list = Handed(in: home) else {
                // Somebody still chooses a folder, or closed the menu again.
                let day = try? home.resourceValues(forKeys: [.creationDateKey]).creationDate
                if let day, day < .now - 86_400 { try? FileManager.default.removeItem(at: home) }
                continue
            }
            // They were for somebody who is not logged in here any more.
            guard list.account == Common.account?.id else { Handed.forget(home); continue }
            // iOS tells us now what it did while we slept.
            let line = Handed.line(of: home)
            for _ in 0..<20 {
                let running = await line.allTasks.count
                if running + list.files.count(where: { Handed.hasArrived($0, in: home) != nil }) >= list.files.count { break }
                try? await Task.sleep(for: .milliseconds(100))
            }
            // Without an answer they are better off with iOS, which waits for the network.
            guard let missing = try? await missing(of: list, in: home) else { continue }
            Handed.stop(home)
            var some: [Upload] = []
            for (file, isKnown) in missing where FileManager.default.fileExists(atPath: home.appending(path: file.file).path(percentEncoded: false)) {
                let name = UUID().uuidString
                // A copy takes no room here. The first one stays until the list of uploads knows about it.
                do {
                    try FileManager.default.makeOwn(Upload.outbox)
                    try FileManager.default.copyItem(at: home.appending(path: file.file), to: Upload.outbox.appending(path: name))
                } catch { continue homes }
                some.append(Upload(
                    batch: .mine, file: name, folder: list.folder, path: file.path, bytes: file.bytes, changedAt: file.changedAt,
                    ifExists: .keepBoth, step: isKnown ? .ready : .new, address: isKnown ? file.address : nil))
            }
            if !some.isEmpty { await clearIfOver() }
            if await put(some) { try? FileManager.default.removeItem(at: home) }
        }
    }

    /// Those that the server does not have, and whether it has a part of them already.
    private func missing(of list: Handed, in home: URL) async throws -> [(Handed.File, isKnown: Bool)] {
        let api = try Common.api()
        var missing: [(Handed.File, isKnown: Bool)] = []
        let files = list.files.filter { Handed.hasArrived($0, in: home) != true }
        for one in files {
            guard let address = one.address else { continue }
            do {
                let there: Progress = try await api.get("uploads/\(address)")
                if there.file == nil { missing.append((one, true)) }
            } catch Trouble.refused(let status, _) where [404, 410].contains(status) { missing.append((one, false)) }
        }
        let others = files.filter { $0.address == nil }
        if others.isEmpty { return missing }
        do {
            let asked = others.map { OnDevice(bytes: $0.bytes, changedAt: $0.changedAt?.formatted(.iso8601), path: $0.path) }
            let there: Compared = try await api.post("folders/\(list.folder)/compare", asked)
            return missing + others.indices.filter { !there.same.contains($0) }.map { (others[$0], false) }
        } catch Trouble.refused(let status, _) where [403, 404].contains(status) {
            // The folder is gone. Then the list of uploads says so.
            return missing + others.map { ($0, false) }
        }
    }
}
