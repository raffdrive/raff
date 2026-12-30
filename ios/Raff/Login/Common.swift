import Foundation

/// Who is logged in, and where.
nonisolated struct Account: Codable, Hashable, Sendable {
    var address: URL
    var id: String
    var name: String
    var email: String
    /// The top folder of their own drive.
    var folder: String
    var scansFiles: Bool
    var isAdmin: Bool
}

/// What the app and the small programs beside it can all read: the share menu, the Files app and the messages.
/// Each of them runs alone, and iOS lets them meet only here.
nonisolated enum Common {
    static let group = "group.app.raffdrive"
    static let folder = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) ?? .temporaryDirectory

    static func get<T: Decodable>(_ type: T.Type, _ key: String) -> T? {
        UserDefaults(suiteName: group)?.data(forKey: key).flatMap { try? JSONDecoder.plain.decode(T.self, from: $0) }
    }

    static func set(_ key: String, _ value: (some Encodable)?) {
        UserDefaults(suiteName: group)?.set(value.flatMap { try? JSONEncoder().encode($0) }, forKey: key)
    }

    static var account: Account? { Common.get(Account.self, "account") }

    /// The lock of the app is on.
    static var isLocked: Bool { Common.get(Closed.self, "choices")?.isLocked == true }
    private struct Closed: Decodable { var isLocked: Bool }

    /// Whose files are in the Files app. While it closes, only what waits there still goes up.
    struct FilesApp: Codable { var account: String; var isClosing = false }
    static var filesApp: FilesApp? { Common.get(FilesApp.self, "files app") }

    /// New files in the Files app that are not on the server yet, an empty file for each, with its ID as the name. iOS knows only of those that
    /// were there before.
    static let coming = folder.appending(path: "coming")
    static func coming(_ id: String) -> URL { coming.appending(path: id.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? id) }

    /// To ask as the person who is logged in, without the app.
    static func api() throws -> Api {
        guard let account, let key = Keychain.read("key") else { throw Trouble.notLoggedIn }
        return Api(address: account.address, key: key)
    }
}
