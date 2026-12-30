import AuthenticationServices
import CryptoKit
import Foundation
import Observation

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

/// Logging in, once per device. It happens in the browser, on our own website, so every way to log in works
/// there: SSO, passkeys, passwords. See `server/api/src/apps.rs` for the other half.
@Observable final class Login: NSObject {
    private(set) var account: Account?
    private(set) var key: String?
    /// The server was updated and this app was not, or the other way round.
    var isTooOld: Trouble?
    /// Somebody else must not see what this device knows.
    @ObservationIgnored var forgetAll: () async -> Void = {}
    private let store: Store
    private var visit: ASWebAuthenticationSession?
    private var waiting: CheckedContinuation<URL?, any Error>?
    private var visited: URL?
    private var proving: Task<Bool, Never>?

    init(_ store: Store) {
        self.store = store
        account = store.setting(Account.self, "account")
        key = Keychain.read("key")
        super.init()
        // The keychain stays when somebody deletes the app.
        if account == nil, key != nil { Keychain.save("key", nil); key = nil }
    }

    /// To ask as the person who is logged in. Nobody else can.
    var api: Api {
        get throws {
            guard let account, let key else { throw Trouble.notLoggedIn }
            var api = Api(address: account.address, key: key)
            api.prove = { [weak self] in await self?.prove() ?? false }
            return api
        }
    }

    /// Opens the browser, and comes back with a key. False if they changed their mind.
    func enter(_ door: Door) async throws -> Bool {
        let secret = newSecret()
        guard let code = try await visit(door.address, secret, proves: nil) else { return false }
        let new: DeviceKey = try await Api(address: door.address).post("app/login", ComeIn(code: code, secret: secret))
        let start: Start = try await Api(address: door.address, key: new.key).get("start")
        guard let me = start.me else { throw Trouble.strange }
        if account?.address != door.address || account?.id != me.id { await forgetAll() }
        // In this order, or a key could go to the wrong server if the app is closed in between.
        Keychain.save("key", nil)
        remember(me, start, door.address)
        Keychain.save("key", new.key)
        key = new.key
        return true
    }

    /// Before something important, the server wants to know again who holds this device.
    /// Several questions at once ask only once.
    private func prove() async -> Bool {
        let task = proving ?? Task { await reallyProve() }
        proving = task
        defer { proving = nil }
        return await task.value
    }

    private func reallyProve() async -> Bool {
        guard let account else { return false }
        let secret = newSecret()
        guard let code = try? await visit(account.address, secret, proves: account.id), let api = try? api else {
            return false
        }
        return (try? await api.tell("POST", "app/proved", ComeIn(code: code, secret: secret))) != nil
    }

    private func visit(_ address: URL, _ secret: String, proves: String?) async throws -> String? {
        let asked = Data(SHA256.hash(data: Data(secret.utf8)))
        var question = [
            URLQueryItem(name: "secret", value: asked.base64Url), URLQueryItem(name: "phone", value: UIDevice.current.name),
        ]
        if let proves { question.append(URLQueryItem(name: "prove", value: proves)) }
        let page = address.appending(path: "app").appending(queryItems: question)
        // Only one can be open, and the newest one counts.
        visit?.cancel()
        came(.success(nil))
        let back: URL? = try await withCheckedThrowingContinuation { goOn in
            waiting = goOn
            let new = ASWebAuthenticationSession(url: page, callbackURLScheme: "app.raffdrive") { @Sendable [weak self] url, error in
                let isOver = error == nil || (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin
                let result: Result<URL?, any Error> = isOver ? .success(url) : .failure(error ?? Trouble.strange)
                Task { @MainActor in self?.came(result, from: page) }
            }
            new.presentationContextProvider = self
            (visit, visited) = (new, page)
            // If iOS cannot open it, it says nothing more.
            if !new.start() { came(.failure(Trouble.strange)) }
        }
        let parts = back.flatMap { URLComponents(url: $0, resolvingAgainstBaseURL: false) }
        return parts?.queryItems?.first { $0.name == "code" }?.value
    }

    private func came(_ result: Result<URL?, any Error>, from page: URL? = nil) {
        // One that was replaced says that it was cancelled, a little later.
        if let page, page != visited { return }
        waiting?.resume(with: result)
        (waiting, visit, visited) = (nil, nil, nil)
    }

    private func newSecret() -> String { SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) }.base64Url }

    private func remember(_ me: Me, _ start: Start, _ address: URL) {
        let new = Account(
            address: address, id: me.id, name: me.name, email: me.email, folder: me.folder,
            scansFiles: start.scansFiles, isAdmin: me.isAdmin)
        guard new != account else { return }
        account = new
        store.set("account", new)
    }

    /// Their name and what they may do can change while they are logged in.
    func lookAgain() async throws {
        guard let before = account, key != nil else { return }
        let start: Start = try await api.get("start")
        isTooOld = start.api < API ? .serverTooOld : nil
        // Whoever logged out while the server answered stays logged out.
        if let me = start.me, account == before, key != nil { remember(me, start, before.address) }
    }

    /// The server does not know this device any more. What waits to be uploaded stays.
    func wasLoggedOut() {
        key = nil
        Keychain.save("key", nil)
    }

    /// Works without a network too: then the key is gone here, and the website still lists this device.
    func logOut() async {
        let api = try? api
        wasLoggedOut()
        account = nil
        store.set("account", nil as Account?)
        await forgetAll()
        try? await api?.tell("POST", "logout")
    }
}

extension Login: ASWebAuthenticationPresentationContextProviding {
    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        window ?? ASPresentationAnchor()
    }
}

nonisolated extension Data {
    var base64Url: String {
        base64EncodedString().replacing("+", with: "-").replacing("/", with: "_").replacing("=", with: "")
    }
}
