import Foundation

/// So this app and the server know whether they understand each other. The server has the other half in `api/src/fit.rs`.
nonisolated let API = 1

/// Everything that can go wrong between this app and the server.
nonisolated enum Trouble: Error {
    /// The server got the question and said no.
    case refused(status: Int, why: String?)
    /// An answer that this app cannot read: no Raff, or a much newer one.
    case strange
    /// There is something at this address, but it is not Raff. Or it is no address at all.
    case noRaff
    case serverTooOld
    case notLoggedIn
    /// Somebody told iOS that Raff may not look into the network at home.
    case networkNotAllowed
    /// This device has no room left.
    case full
    /// A file on this device that was moved, changed or deleted.
    case unreadable

    /// What the server said. Without a reason it can be something in between, for example a proxy while
    /// Raff starts again. It cannot know what is there and who may see it.
    var status: Int? {
        guard case .refused(let status, let why) = self else { return nil }
        return why == nil && [401, 403, 404].contains(status) ? 502 : status
    }

    /// Asking again would not change this answer. A newer app would, so with 426 everything waits for it.
    var isFinal: Bool {
        guard let status else { return true }
        return (status < 500 || status == 507) && ![408, 423, 425, 426, 429].contains(status)
    }
}

nonisolated func statusOf(_ error: any Error) -> Int? { (error as? Trouble)?.status }

/// It would not work the next time either.
nonisolated func isFinal(_ error: any Error) -> Bool { (error as? Trouble)?.isFinal ?? false }

nonisolated extension JSONDecoder {
    static var plain: JSONDecoder { JSONDecoder() }
}

/// All questions to one server. With the key of this device, the person who logged in asks them.
nonisolated struct Api: Sendable {
    let address: URL
    var key: String?
    /// So long may the server be silent.
    var patience: TimeInterval = 30
    /// Before something important: is it still them?
    var prove: @Sendable () async -> Bool = { false }

    static let session: URLSession = {
        let how = URLSessionConfiguration.default
        how.httpMaximumConnectionsPerHost = 8
        how.urlCache = nil
        how.httpAdditionalHeaders = ["User-Agent": agent]
        return URLSession(configuration: how)
    }()

    static let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0"
    static let agent = "Raff/\(version) (iPhone; iOS \(ProcessInfo.processInfo.operatingSystemVersion.majorVersion))"

    /// The same, for what takes the server a while.
    func patient(minutes: Double = 2) -> Api {
        var api = self
        api.patience = minutes * 60
        return api
    }

    /// The address of something on the server, such as `files/{id}/picture`.
    func at(_ path: String, _ question: [String: String?] = [:]) -> URL {
        let url = address.appending(path: "api").appending(path: path)
        let items = question.compactMap { name, value in value.map { URLQueryItem(name: name, value: $0) } }
        // A plus means a space to the server.
        guard !items.isEmpty, var parts = URLComponents(url: url, resolvingAgainstBaseURL: false) else { return url }
        parts.queryItems = items.sorted { $0.name < $1.name }
        parts.percentEncodedQuery = parts.percentEncodedQuery?.replacing("+", with: "%2B")
        return parts.url ?? url
    }

    /// With the key of this device, and what this app understands. Only for questions to this server.
    func request(_ url: URL, _ method: String = "GET") -> URLRequest {
        var request = URLRequest(url: url, timeoutInterval: patience)
        request.httpMethod = method
        for (name, value) in headers { request.setValue(value, forHTTPHeaderField: name) }
        return request
    }

    var headers: [String: String] {
        var all = ["raff-app": "\(API)", "Accept-Language": Bundle.main.preferredLocalizations.first ?? "en"]
        if let key { all["Authorization"] = "Bearer \(key)" }
        return all
    }

    /// Sends it, and gives the answer back if the server said yes.
    @concurrent func send(_ request: URLRequest) async throws -> (Data, HTTPURLResponse) {
        let (data, answer) = try await Self.session.data(for: request)
        return (data, try Self.check(answer, data))
    }

    static func check(_ answer: URLResponse?, _ data: Data) throws -> HTTPURLResponse {
        guard let answer = answer as? HTTPURLResponse else { throw Trouble.strange }
        guard (200..<300).contains(answer.statusCode) else {
            let why = try? JSONDecoder.plain.decode(ApiError.self, from: data).message
            throw Trouble.refused(status: answer.statusCode, why: why)
        }
        return answer
    }

    static func read<T: Decodable>(_ data: Data) throws -> T {
        do { return try JSONDecoder.plain.decode(T.self, from: data) } catch { throw Trouble.strange }
    }

    @concurrent private func answer(
        _ method: String, _ path: String, _ question: [String: String?], _ body: (some Encodable & Sendable)?, password: String? = nil
    ) async throws -> Data {
        var request = request(at(path, question), method)
        request.unlock(password)
        if let body {
            request.httpBody = try JSONEncoder().encode(body)
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        do {
            return try await send(request).0
        } catch {
            guard case Trouble.refused(status: 428, _) = error, await prove() else { throw error }
            return try await send(request).0
        }
    }

    @concurrent func get<T: Decodable & Sendable>(_ path: String, _ question: [String: String?] = [:], password: String? = nil) async throws -> T {
        try Self.read(await answer("GET", path, question, nil as String?, password: password))
    }

    /// Something that is no JSON. It stays in memory.
    @concurrent func data(_ path: String, _ question: [String: String?], password: String?) async throws -> Data {
        try await answer("GET", path, question, nil as String?, password: password)
    }

    @concurrent func post<T: Decodable & Sendable>(_ path: String, _ body: (some Encodable & Sendable)?) async throws -> T {
        try Self.read(await answer("POST", path, [:], body))
    }

    @concurrent func post<T: Decodable & Sendable>(_ path: String) async throws -> T {
        try Self.read(await answer("POST", path, [:], nil as String?))
    }

    /// For what has no answer except that it worked.
    @concurrent func tell(_ method: String, _ path: String, _ body: (some Encodable & Sendable)?) async throws {
        _ = try await answer(method, path, [:], body)
    }

    @concurrent func tell(_ method: String, _ path: String) async throws {
        _ = try await answer(method, path, [:], nil as String?)
    }
}

nonisolated extension URLRequest {
    /// What opens a locked file. In a header, because addresses are written into logs.
    mutating func unlock(_ password: String?) {
        guard let password else { return }
        let plain = CharacterSet(charactersIn: "a"..."z").union(.init(charactersIn: "A"..."Z")).union(.init(charactersIn: "0"..."9"))
        setValue(password.addingPercentEncoding(withAllowedCharacters: plain), forHTTPHeaderField: "Raff-Password")
    }
}

/// JSON does not say a field that is nothing. For a few of them, nothing is an answer too.
nonisolated struct Nullable<T: Encodable & Sendable>: Encodable, Sendable {
    var value: T?
    func encode(to encoder: any Encoder) throws {
        var box = encoder.singleValueContainer()
        if let value { try box.encode(value) } else { try box.encodeNil() }
    }
}
