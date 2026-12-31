import SwiftUI

/// What somebody can do with files. All of it shows at once. Then a line says what happened, often with a way
/// back, and it also goes on when somebody leaves the screen.
final class Actions {
    private let files: Files, answers: Answers, notices: Notices
    private let api: () throws -> Api
    private var sending: Task<Void, Never>?

    init(_ files: Files, _ answers: Answers, _ notices: Notices, _ api: @escaping () throws -> Api) {
        (self.files, self.answers, self.notices, self.api) = (files, answers, notices, api)
    }

    private struct ToFolder: Encodable { var folder: String? }

    private func place(_ id: String, _ folder: String?) async throws {
        try await api().tell("PATCH", "items/\(id)", NewPlace(folder: folder, name: nil))
    }

    /// Throws if the server does not want this name.
    func rename(_ item: Entry, _ name: String) async throws {
        var new = item
        (new.name, new.place) = (name, Raff.place(of: name))
        let trouble = await files.change([item]) { _ in new } _: { [api] in
            try await api().tell("PATCH", "items/\($0.id)", NewPlace(folder: nil, name: name))
        }.trouble
        if let trouble { throw trouble }
    }

    /// What worked. If something did not, a line says why.
    private func change(_ items: [Entry], _ now: (Entry) -> Entry?, _ send: @escaping @MainActor @Sendable (Entry) async throws -> Void) async -> [Entry] {
        let (done, trouble) = await files.change(items, now, send)
        if let trouble { notices.tell(explain(trouble)) }
        return done
    }

    func move(_ items: [Entry], to folder: String, _ name: String) {
        Task {
            let moving = items.filter { $0.id != folder && $0.folder != folder }
            let done = await change(moving) { var it = $0; it.folder = folder; return it } _: { try await self.place($0.id, folder) }
            guard let first = done.first else { return }
            let text = t("moved", done.count, first.name, name)
            // Whoever may not see where it was cannot put it back.
            if done.contains(where: { $0.folder == nil }) { return notices.tell(text) }
            notices.tell(text, t("undo")) {
                Task { _ = await self.change(done) { $0 } _: { try await self.place($0.id, $0.folder) } }
            }
        }
    }

    func copy(_ items: [Entry], to folder: String, _ name: String) {
        Task {
            var copies: [Copied] = []
            // A folder with very many files takes the server a while.
            let one: @MainActor @Sendable (Entry) async throws -> Void = {
                copies.append(try await self.api().patient(minutes: 10).post("items/\($0.id)/copy", CopyInto(folder: folder)))
            }
            let failed: [String: any Error]
            if items.count == 1 {
                failed = await notices.tellWhile(t("copying", items[0].name, name)) { await files.each(items, one) }
            } else {
                let says = { (part: Double) in t("copying_some", Int((part * Double(items.count)).rounded()), items.count, name) }
                failed = await notices.tellPart(says(0), says: says) { tell in
                    await files.each(items) { try await one($0); tell(Double(copies.count) / Double(items.count)) }
                }
            }
            Task { try? await files.askNow() }
            let why = failed.values.first.map(explain)
            guard let first = copies.first else { return notices.tell(why ?? "") }
            let done = why.map { t("copied_some", copies.count, items.count, name) + " " + $0 } ?? t("copied", copies.count, first.name, name)
            notices.tell(done, t("undo")) {
                Task {
                    for it in copies { try? await self.api().tell("DELETE", "items/\(it.id)") }
                    try? await self.files.askNow()
                }
            }
        }
    }

    /// Gives back the ID of what the picture became: the same one, or a new one beside it.
    func edit(_ item: Entry, _ edit: Edit) async -> String? {
        do {
            // As long as the server takes at most: a large picture, or one that waits for others.
            let became: Edited = try await api().patient(minutes: 5).post("files/\(item.id)/edit", edit)
            try? await files.askNow()
            if became.id != item.id {
                notices.tell(t("edit_saved_beside"))
                return became.id
            }
            // The new one is there before the old one goes, so nothing blinks.
            if let new = await files.these([item.id]).first { _ = try? await sharp(new) }
            notices.tell(t("edit_saved"), t("undo")) {
                work {
                    try await self.api().tell("POST", "files/\(item.id)/versions/\(edit.version)/restore")
                    try? await self.files.askNow()
                }
            }
            return item.id
        } catch {
            notices.tell(explain(error))
            return nil
        }
    }

    /// What is in a zip, into a new folder beside it.
    func unpack(_ zip: Entry) {
        Task {
            do {
                let done: Unpacked = try await notices.tellWhile(t("unpacking", zip.name)) {
                    try await api().patient(minutes: 10).post("files/\(zip.id)/unpack")
                }
                Task { try? await files.askNow() }
                let why = done.stopped ?? done.problems.first.map { "\($0.path): \($0.why)" }
                let text = why.map { t("unpacked_some", done.name) + " " + $0 } ?? t("unpacked", done.files, done.name)
                guard let folder = done.id else { return notices.tell(text) }
                notices.tell(text, t("open")) { raff.open(.folder(id: folder, name: done.name)) }
            } catch { notices.tell(explain(error)) }
        }
    }

    func remove(_ items: [Entry]) {
        raff.leave(Set(items.map(\.id)))
        Task {
            let done = await change(items) { _ in nil } _: { try await self.api().tell("DELETE", "items/\($0.id)") }
            guard let first = done.first else { return }
            notices.tell(t("removed", done.count, first.name), t("undo")) {
                Task { _ = await self.change(done) { $0 } _: { try await self.bringBack($0.id) } }
            }
        }
    }

    @discardableResult func bringBack(_ id: String) async throws -> Back { try await api().post("items/\(id)/restore") }

    func star(_ items: [Entry], _ isStarred: Bool) {
        Task {
            _ = await change(items) { var it = $0; it.isStarred = isStarred; return it } _: {
                try await self.api().tell(isStarred ? "PUT" : "DELETE", "items/\($0.id)/star")
            }
            try? await files.load("starred")
        }
    }

    func tag(_ items: [Entry], _ tag: String, isOn: Bool) {
        Task {
            let changing = items.filter { $0.tagIds.contains(tag) != isOn }
            _ = await change(changing) {
                var it = $0
                it.tags = (it.tagIds.filter { $0 != tag } + (isOn ? [tag] : [])).joined(separator: " ")
                return it
            } _: { try await self.api().tell(isOn ? "PUT" : "DELETE", "tags/\(tag)/items/\($0.id)") }
        }
    }

    func copyLink(_ item: Entry) {
        Task {
            do {
                let link: PublicLink? = try await api().get("items/\(item.id)/link")
                if let link { copy(link.address) } else { notices.tell(t("link_none")) }
            } catch { notices.tell(explain(error)) }
        }
    }

    func copy(_ text: String) {
        UIPasteboard.general.string = text
        notices.tell(t("link_copied"))
    }

    /// To another app, or into the Files of this iPhone. Both are in the same sheet of iOS.
    func send(_ items: [Entry]) {
        sending?.cancel()
        sending = Task {
            do {
                var all: [URL] = []
                for item in items {
                    if let here = raff.copies.have(item) { all.append(here); continue }
                    all.append(try await notices.tellPart(t("handing", item.name), stop: { [weak self] in self?.sending?.cancel() }) { tell in
                        try await raff.copies.get(item, tell: tell)
                    })
                    try Task.checkCancellation()
                }
                show(all)
            } catch { if !isCancelled(error) { notices.tell(explain(error)) } }
        }
    }

    func show(_ things: [Any]) {
        guard let top = window?.rootViewController?.top else { return }
        let sheet = UIActivityViewController(activityItems: things, applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = top.view
        sheet.popoverPresentationController?.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.maxY - 80, width: 0, height: 0)
        top.present(sheet, animated: true)
    }
}

extension Raff {
    static func place(of name: String) -> String { placeOf(name) }
}

var window: UIWindow? {
    UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
}

extension UIViewController {
    var top: UIViewController { presentedViewController?.top ?? self }
}
