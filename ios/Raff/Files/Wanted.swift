import Foundation

/// What a search asks for: words, and filters by the names that they have in the address of the website.
nonisolated struct Wanted: Hashable, Codable, Sendable {
    var text = ""
    var filters: [Filter: String] = [:]

    /// With only a folder there is nothing to look for yet.
    var isAsked: Bool { !words.isEmpty || filters.keys.contains { $0 != .in } }
    var words: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// Everything that the server has to know. Its days are the days of this device.
    func question(_ more: [String: String?] = [:]) -> [String: String?] {
        var all = more
        for (filter, value) in filters { all[filter.rawValue] = value }
        all["text"] = words.isEmpty ? nil : words
        all["zone"] = TimeZone.current.identifier
        return all
    }

    func with(_ filter: Filter, _ value: String?) -> Wanted {
        var new = self
        new.filters[filter] = value
        return new
    }

    /// As the website has it behind the `?`.
    var address: String {
        var parts = URLComponents()
        let words = words.isEmpty ? [] : [URLQueryItem(name: "text", value: words)]
        parts.queryItems = words + filters.sorted { $0.key.rawValue < $1.key.rawValue }.map { URLQueryItem(name: $0.key.rawValue, value: $0.value) }
        return parts.percentEncodedQuery?.replacing("+", with: "%2B") ?? ""
    }

    static func of(_ address: String) -> Wanted {
        let items = URLComponents(string: "?\(address.replacing("+", with: "%20"))")?.queryItems ?? []
        var wanted = Wanted()
        for it in items {
            if it.name == "text" { wanted.text = it.value ?? "" }
            if let filter = Filter(rawValue: it.name) { wanted.filters[filter] = it.value }
        }
        return wanted
    }

    /// From three days before until three days after, for what belongs together.
    static func around(_ day: Date) -> Wanted {
        let calendar = Calendar.current
        let ends = [-3, 3].compactMap { calendar.date(byAdding: .day, value: $0, to: day) }
        return Wanted(filters: [.date: days(ends[0], ends[1])])
    }

    static func days(_ from: Date, _ until: Date) -> String {
        let words = [from, until].map { $0.formatted(Date.ISO8601FormatStyle(timeZone: .current).year().month().day()) }
        return words[0] == words[1] ? words[0] : "\(words[0])..\(words[1])"
    }
}
