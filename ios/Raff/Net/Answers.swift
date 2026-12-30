import Foundation
import Observation

/// What the server said about something. The last answer stays until there is a new one.
@Observable final class Answer<T: Sendable> {
    private(set) var now: T?
    private(set) var trouble: (any Error)?
    private let ask: () async throws -> T
    private var changes = 0

    init(_ ask: @escaping () async throws -> T) { self.ask = ask }

    // Without this line, Swift 6.2 cannot compile a class like this one.
    nonisolated deinit {}

    /// If somebody changes it while the server answers, that answer is already old, so it asks again.
    func load() async {
        do {
            while true {
                let before = changes
                let new = try await ask()
                if before == changes {
                    now = new
                    trouble = nil
                    return
                }
            }
        } catch {
            if !isCancelled(error) { trouble = error }
        }
    }

    func set(_ new: T?) {
        now = new
        changes += 1
    }
}

/// What only the server knows, and nobody needs without a network.
final class Answers {
    private var known: [String: AnyObject] = [:]
    private let api: () throws -> Api

    init(_ api: @escaping () throws -> Api) { self.api = api }

    private func of<T: Sendable>(_ key: String, _ ask: @escaping (Api) async throws -> T) -> Answer<T> {
        if let old = known[key] as? Answer<T> { return old }
        let new = Answer { [api] in try await ask(api()) }
        known[key] = new
        return new
    }

    func bin(_ drive: String) -> Answer<Trash> {
        of("bin \(drive)") { try await $0.get("drives/\(drive)/trash", ["most": "200"]) }
    }

    func binAfter(_ drive: String, _ after: String) async throws -> Trash {
        try await api().get("drives/\(drive)/trash", ["after": after, "most": "200"])
    }

    func storage(_ drive: String) -> Answer<StorageParts> {
        of("storage \(drive)") { try await $0.get("drives/\(drive)/storage") }
    }

    /// Who may open it.
    func access(_ item: String) -> Answer<[Access]> { of("access \(item)") { try await $0.get("items/\(item)/access") } }

    func link(_ item: String) -> Answer<PublicLink?> { of("link \(item)") { try await $0.get("items/\(item)/link") } }

    func versions(_ file: String) -> Answer<[Version]> {
        of("versions \(file)") { try await $0.get("files/\(file)/versions") }
    }

    func activity(_ item: String) -> Answer<Activity> {
        of("activity \(item)") { try await $0.get("items/\(item)/activity", ["most": "50"]) }
    }

    func activityAfter(_ item: String, _ after: String) async throws -> Activity {
        try await api().get("items/\(item)/activity", ["after": after, "most": "50"])
    }

    /// What is in a zip, or in one folder of it.
    func inside(_ zip: String, _ folder: String) -> Answer<ZipFolder> {
        of("inside \(zip) \(folder)") { try await $0.patient().get("files/\(zip)/inside", ["folder": folder]) }
    }

    /// What the camera wrote into a photo.
    func photo(_ file: String, _ version: String?) -> Answer<PhotoAbout> {
        of("photo \(file) \(version ?? "")") { try await $0.get("files/\(file)/about") }
    }

    func news() -> Answer<NewsList> { of("news") { try await $0.get("news", ["most": "50"]) } }

    func newsAfter(_ after: String) async throws -> NewsList {
        try await api().get("news", ["after": after, "most": "50"])
    }

    /// Which version the server and this app have, and the newest one there is.
    func versions() -> Answer<Versions> { of("versions") { try await $0.get("version", ["app": Api.version]) } }

    func devices() -> Answer<[Device]> { of("devices") { try await $0.get("devices") } }

    func forgetAll() { known = [:] }
}
