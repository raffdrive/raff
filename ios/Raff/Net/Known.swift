import Foundation

/// One of some words that the server uses. A newer server may use more of them than this app knows.
nonisolated protocol Known: RawRepresentable, Codable, Hashable, Sendable, CaseIterable where RawValue == String {
    static var unknown: Self { get }
}

nonisolated extension Known {
    init(from decoder: any Decoder) throws {
        let word = try decoder.singleValueContainer().decode(String.self)
        self = Self(rawValue: word) ?? .unknown
    }
}

nonisolated extension Level {
    /// Everything that a lower one may.
    func may(_ least: Level) -> Bool {
        let order: [Level] = [.unknown, .view, .edit, .manage, .owner]
        return order.firstIndex(of: self) ?? 0 >= order.firstIndex(of: least) ?? 0
    }
}
