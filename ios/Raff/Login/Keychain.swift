import Foundation
import Security

/// The key of this device lies where the iPhone keeps passwords. It does not leave it, not in a backup either.
nonisolated enum Keychain {
    private static func place(_ name: String) -> [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: "app.raffdrive", kSecAttrAccount: name]
    }

    static func read(_ name: String) -> String? {
        var found: CFTypeRef?
        let what = place(name).merging([kSecReturnData: true]) { $1 }
        guard SecItemCopyMatching(what as CFDictionary, &found) == errSecSuccess else { return nil }
        return (found as? Data).flatMap { String(data: $0, encoding: .utf8) }
    }

    static func save(_ name: String, _ value: String?) {
        SecItemDelete(place(name) as CFDictionary)
        guard let value else { return }
        // Uploads go on while the iPhone is locked. Then it still has to be readable.
        let new = place(name).merging([
            kSecValueData: Data(value.utf8), kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecAttrAccessGroup: Common.group,
        ]) { $1 }
        SecItemAdd(new as CFDictionary, nil)
    }
}
