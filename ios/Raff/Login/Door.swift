import Foundation

/// A Raff that answers.
struct Door: Hashable {
    let address: URL
    let start: Start
    /// Others in the same network can read along.
    var isOpenToAll: Bool { address.scheme != "https" }
}

/// Finds the server behind what somebody typed: `files.example.com`, or the whole address of a page that
/// they copied. Always with https first. Without it only at home, where nobody has a certificate, or if
/// they typed `http` themselves.
func findDoor(_ typed: String) async throws -> Door {
    let text = typed.trimmingCharacters(in: .whitespacesAndNewlines)
    if text.contains("://") {
        guard let url = URL(string: text), url.host() != nil else { throw Trouble.noRaff }
        return try await knock(url)
    }
    guard let safe = URL(string: "https://\(text)"), let host = safe.host() else { throw Trouble.noRaff }
    do {
        return try await knock(safe)
    } catch Trouble.networkNotAllowed {
        throw Trouble.networkNotAllowed
    } catch {
        guard isAtHome(host), let open = URL(string: "http://\(text)"), let door = try? await knock(open) else {
            throw error
        }
        return door
    }
}

private func knock(_ url: URL) async throws -> Door {
    var api = Api(address: top(url))
    api.patience = 10
    do {
        // It may send us on, for example from http to https. That is where Raff really is.
        let (data, answer) = try await patiently { try await api.send(api.request(api.at("start"))) }
        let start: Start = try Api.read(data)
        if start.api < API { throw Trouble.serverTooOld }
        return Door(address: top(answer.url ?? url), start: start)
    } catch Trouble.strange {
        throw Trouble.noRaff
    } catch Trouble.refused(let status, _) where (400..<500).contains(status) && status != 426 {
        throw Trouble.noRaff
    }
}

/// The first time, iOS asks whether Raff may look into the network at home. Until they answered, nothing is there.
private func patiently<T>(_ work: () async throws -> T) async throws -> T {
    for _ in 0..<15 {
        do { return try await work() } catch {
            guard isNotAllowed(error) else { throw error }
            try await Task.sleep(for: .seconds(1))
        }
    }
    throw Trouble.networkNotAllowed
}

private func isNotAllowed(_ error: any Error) -> Bool {
    (error as? URLError)?.code == .notConnectedToInternet && "\((error as NSError).userInfo)".contains("Local network prohibited")
}

private func top(_ url: URL) -> URL {
    var parts = URLComponents(url: url, resolvingAgainstBaseURL: false) ?? URLComponents()
    (parts.path, parts.query, parts.fragment) = ("/", nil, nil)
    return parts.url ?? url
}

/// The name of a computer in the same house, or an address that the internet does not know.
nonisolated func isAtHome(_ host: String) -> Bool {
    let parts = host.split(separator: ".").map { Int($0) }
    if parts.count == 4, let one = parts[0], let two = parts[1], parts[2] != nil, parts[3] != nil {
        switch one {
        case 10, 127: return true
        case 192: return two == 168
        case 172: return (16...31).contains(two)
        case 100: return (64...127).contains(two)
        default: return false
        }
    }
    if host.contains(":") { return host == "::1" || host.hasPrefix("fc") || host.hasPrefix("fd") || host.hasPrefix("fe8") }
    return !host.contains(".") || [".local", ".lan", ".home", ".internal", ".home.arpa"].contains { host.hasSuffix($0) }
}
