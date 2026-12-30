import CryptoKit
import Foundation

/// A message that came while Raff was closed. On its way nobody could read it: not Apple, and not who hands it over.
nonisolated struct Told: Sendable {
    var news: News
    /// So many more of the same kind came at the same time.
    var others: Int
    private var text: Data

    private static let place = "told"
    private struct Others: Decodable { var others: Int? }

    init?(_ text: Data) {
        // One of a newer server can be of a kind that this app does not know.
        guard let news = try? JSONDecoder.plain.decode(News.self, from: text), news.kind != .unknown else { return nil }
        (self.news, self.text) = (news, text)
        others = (try? JSONDecoder.plain.decode(Others.self, from: text))?.others ?? 0
    }

    /// From a message that was shown.
    init?(_ info: [AnyHashable: Any]) {
        guard let text = info[Self.place] as? String else { return nil }
        self.init(Data(text.utf8))
    }

    var info: [AnyHashable: Any] { [Self.place: String(decoding: text, as: UTF8.self)] }

    var title: String {
        if others > 0, news.kind == .shared { return t("news_shared_more", news.by ?? t("news_somebody"), others + 1) }
        return news.title
    }
}

/// With this only one device can read its messages. It never leaves it.
nonisolated struct PushKey: Codable, Sendable {
    private var secret: Data
    let auth: Data

    static func new() -> PushKey {
        PushKey(secret: P256.KeyAgreement.PrivateKey().rawRepresentation, auth: SymmetricKey(size: .bits128).withUnsafeBytes { Data($0) })
    }

    init(secret: Data, auth: Data) { (self.secret, self.auth) = (secret, auth) }

    static var saved: PushKey? {
        Keychain.read("push").flatMap { try? JSONDecoder.plain.decode(PushKey.self, from: Data($0.utf8)) }
    }

    func save() { Keychain.save("push", (try? JSONEncoder().encode(self)).map { String(decoding: $0, as: UTF8.self) }) }

    /// What the server locks with it.
    var open: Data { (try? P256.KeyAgreement.PrivateKey(rawRepresentation: secret).publicKey.x963Representation) ?? Data() }

    /// Web Push, RFC 8291: the same as every browser gets.
    func unlock(_ message: Data) throws -> Data {
        let message = Data(message)
        guard message.count > 21, message.count > 21 + Int(message[20]) else { throw Trouble.strange }
        let (salt, theirs, locked) = (message[..<16], message[21..<21 + Int(message[20])], message[(21 + Int(message[20]))...])
        let mine = try P256.KeyAgreement.PrivateKey(rawRepresentation: secret)
        let both = try mine.sharedSecretFromKeyAgreement(with: P256.KeyAgreement.PublicKey(x963Representation: theirs))
        let about = Data("WebPush: info\0".utf8) + mine.publicKey.x963Representation + theirs
        let first = both.hkdfDerivedSymmetricKey(using: SHA256.self, salt: auth, sharedInfo: about, outputByteCount: 32)
        func part(_ name: String, _ bytes: Int) -> SymmetricKey {
            HKDF<SHA256>.deriveKey(inputKeyMaterial: first, salt: salt, info: Data("Content-Encoding: \(name)\0".utf8), outputByteCount: bytes)
        }
        let nonce = try AES.GCM.Nonce(data: part("nonce", 12).withUnsafeBytes { Data($0) })
        let box = try AES.GCM.SealedBox(nonce: nonce, ciphertext: locked.dropLast(16), tag: locked.suffix(16))
        let text = try AES.GCM.open(box, using: part("aes128gcm", 16))
        // Behind the text is a 2, and then nothing but zeros.
        guard let end = text.lastIndex(where: { $0 != 0 }), text[end] == 2 else { throw Trouble.strange }
        return text[..<end]
    }
}
