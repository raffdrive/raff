import CryptoKit
import FileProvider
import Foundation
import UniformTypeIdentifiers

/// A file or a folder, in the words of iOS.
final class Thing: NSObject, NSFileProviderItem, @unchecked Sendable {
    let itemIdentifier, parentItemIdentifier: NSFileProviderItemIdentifier
    let filename: String
    /// As the server has it. Other systems allow letters that the iPhone does not.
    let name: String
    let isFolder: Bool
    let level: Level
    /// The folder that it can be moved out of. The places at the top have none.
    let folder: String?
    let version: String?
    let documentSize: NSNumber?
    let contentModificationDate: Date?
    let isShared: Bool

    private init(
        _ id: String, _ name: String, in parent: NSFileProviderItemIdentifier, isFolder: Bool = true, level: Level, folder: String? = nil,
        version: String? = nil, bytes: Int? = nil, changedAt: Date? = nil, isShared: Bool = false
    ) {
        (itemIdentifier, parentItemIdentifier, filename) = (.init(id), parent, safe(name))
        self.name = name
        (self.isFolder, self.level, self.folder, self.version, self.isShared) = (isFolder, level, folder, version, isShared)
        (documentSize, contentModificationDate) = (bytes.map { NSNumber(value: $0) }, changedAt)
    }

    /// Whoever got something from somebody else does not see the folder it is in. Then it lies with what is shared.
    convenience init(_ it: Found) {
        self.init(
            it.id, it.name, in: it.folder.map { .init($0.id) } ?? Self.shared.itemIdentifier, isFolder: it.isFolder, level: it.level, folder: it.folder?.id,
            version: it.version, bytes: it.isFolder ? nil : it.bytes, changedAt: date(it.changedAt), isShared: it.sharedWith > 0 || it.hasLink)
    }

    convenience init(_ it: Item, in folder: String, level: Level) {
        self.init(
            it.id, it.name, in: .init(folder), isFolder: it.isFolder, level: level, folder: folder, version: it.version,
            bytes: it.isFolder ? nil : it.bytes, changedAt: date(it.changedAt), isShared: it.sharedWith > 0 || it.hasLink)
    }

    static let top = Thing(NSFileProviderItemIdentifier.rootContainer.rawValue, "Raff", in: .rootContainer, level: .view)
    static let shared = Thing("shared", t("shared"), in: .rootContainer, level: .view)

    /// My files, the shared drives, and what others share with me.
    static func places() async throws -> [Thing] {
        let drives: [Drive] = try await FilesApp.api().get("drives")
        return drives.map { Thing($0.folder, $0.isMine ? t("my_files") : $0.name, in: .rootContainer, level: $0.level) } + [shared]
    }

    /// So much of a file can be saved that was shared without its folder.
    static let mostAlone = 5_000_000

    /// A folder on the server, and not one of our lists.
    static func isReal(_ id: NSFileProviderItemIdentifier) -> Bool { UUID(uuidString: id.rawValue) != nil }

    var contentType: UTType { isFolder ? .folder : UTType(filenameExtension: endingOf(filename)) ?? .data }

    var capabilities: NSFileProviderItemCapabilities {
        var can: NSFileProviderItemCapabilities = isFolder ? [.allowsReading, .allowsContentEnumerating] : [.allowsReading, .allowsEvicting]
        guard level.may(.edit) else { return can }
        if isFolder { can.insert(.allowsAddingSubItems) } else if folder != nil || (documentSize?.intValue ?? 0) <= Self.mostAlone { can.insert(.allowsWriting) }
        if folder != nil { can.formUnion([.allowsRenaming, .allowsReparenting, .allowsDeleting]) }
        return can
    }

    var itemVersion: NSFileProviderItemVersion {
        // Everything besides the content that can change. More than 128 bytes are not allowed.
        let about = "\(filename)\n\(parentItemIdentifier.rawValue)\n\(level)\n\(isShared)\n\(contentModificationDate?.timeIntervalSince1970 ?? 0)"
        return NSFileProviderItemVersion(contentVersion: Data((version ?? "").utf8), metadataVersion: Data(SHA256.hash(data: Data(about.utf8))))
    }
}
