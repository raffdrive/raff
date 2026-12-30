import Foundation

/// A name from another system can have letters in it that are no part of a name here.
nonisolated func safe(_ name: String) -> String {
    let good = name.replacing("/", with: "_").replacing(":", with: "_")
    return good == "." || good == ".." ? "_" : good
}

nonisolated extension URL {
    var size: Int? { try? resourceValues(forKeys: [.fileSizeKey]).fileSize }
}

/// A part of a big file, as a file of its own.
@concurrent nonisolated func writePart(of whole: URL, from: Int, count: Int, to file: URL) async throws {
    guard let source = try? FileHandle(forReadingFrom: whole) else { throw Trouble.unreadable }
    defer { try? source.close() }
    try source.seek(toOffset: UInt64(from))
    FileManager.default.createFile(atPath: file.path(percentEncoded: false), contents: nil)
    let out = try FileHandle(forWritingTo: file)
    defer { try? out.close() }
    var left = count
    do {
        while left > 0 {
            guard let some = try? source.read(upToCount: min(left, 4 << 20)), !some.isEmpty else { throw Trouble.unreadable }
            try out.write(contentsOf: some)
            left -= some.count
        }
    } catch {
        try? FileManager.default.removeItem(at: file)
        throw error
    }
}

nonisolated extension FileManager {
    func first(in folder: URL) -> URL? { try? contentsOfDirectory(at: folder, includingPropertiesForKeys: nil).first }

    /// A folder for copies of what is on the server, or soon will be. They would only fill somebody's iCloud.
    func makeOwn(_ folder: URL) throws {
        try createDirectory(at: folder, withIntermediateDirectories: true)
        var folder = folder
        var how = URLResourceValues()
        how.isExcludedFromBackup = true
        try? folder.setResourceValues(how)
    }

    /// Some apps lock their files together with the iPhone, but uploads go on in a pocket.
    func staysReadable(_ file: URL) {
        try? setAttributes([.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication], ofItemAtPath: file.path(percentEncoded: false))
    }
}

nonisolated func isFull(_ error: any Error) -> Bool {
    let error = error as NSError
    if case Trouble.full? = error as? Trouble { return true }
    return (error.domain == NSCocoaErrorDomain && error.code == NSFileWriteOutOfSpaceError) || (error.domain == NSPOSIXErrorDomain && error.code == Int(ENOSPC))
        || (error.userInfo[NSUnderlyingErrorKey] as? NSError).map(isFull) == true
}
