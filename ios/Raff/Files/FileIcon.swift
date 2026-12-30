import Nuke
import NukeUI
import SwiftUI

/// White shapes on a square of 24, like single tiles of a Moroccan wall.
struct FileIcon: View {
    var isFolder = false
    var kind = Kind.other
    var size: CGFloat = 42

    init(_ item: Entry, size: CGFloat = 42) { (isFolder, kind, self.size) = (item.isFolder, item.what, size) }
    init(isFolder: Bool, kind: Kind, size: CGFloat = 42) { (self.isFolder, self.kind, self.size) = (isFolder, kind, size) }

    var body: some View {
        let path = isFolder ? folder : shapes[kind] ?? Path()
        let front = isFolder ? Look.accent : .white
        Canvas(rendersAsynchronously: false) { @Sendable canvas, room in
            canvas.scaleBy(x: room.width / 24, y: room.height / 24)
            canvas.fill(path, with: .color(front), style: FillStyle(eoFill: true))
        }
        .frame(width: size, height: size).background(back, in: .rect(cornerRadius: size / 7)).accessibilityHidden(true)
    }

    private var back: Color {
        if isFolder { return Look.soft }
        return switch kind {
        case .pdf: Look.pdf
        case .doc, .text: Look.doc
        case .sheet: Look.sheet
        case .picture: Look.picture
        case .video, .sound: Look.video
        case .zip, .other: Look.zip
        }
    }
}

private let folder = Path(svg: "M5 7.3C5 6.6 5.6 6 6.3 6h3.3c.4 0 .8.2 1 .5l.9 1.2h6.2c.7 0 1.3.6 1.3 1.3v7.7c0 .7-.6 1.3-1.3 1.3H6.3C5.6 18 5 17.4 5 16.7z")

private let shapes: [Kind: Path] = [
    .pdf: "M12 3l2.6 6.4L21 12l-6.4 2.6L12 21l-2.6-6.4L3 12l6.4-2.6zM12 10a2 2 0 1 0 0 4a2 2 0 0 0 0-4z",
    .doc: "M12 3.5l8.5 8.5-8.5 8.5L3.5 12zM12 9l-3 3 3 3 3-3z",
    .text: "M5 5h14v2.6H5zM5 10.7h14v2.6H5zM5 16.4h9V19H5z",
    .sheet: "M5 5h6.2v6.2H5zM12.8 5H19v6.2h-6.2zM5 12.8h6.2V19H5zM12.8 12.8H19V19h-6.2z",
    .picture: "M12 4a3.6 3.6 0 0 1 3.5 4.5A3.6 3.6 0 1 1 15.5 15.5A3.6 3.6 0 1 1 8.5 15.5A3.6 3.6 0 1 1 8.5 8.5A3.6 3.6 0 0 1 12 4zM12 9.8a2.2 2.2 0 1 0 0 4.4a2.2 2.2 0 0 0 0-4.4z",
    .video: "M7 4.5l12.5 7.5L7 19.5z",
    .sound: "M9 5l10-2v12.2a2.9 2.9 0 1 1-2-2.7V7.4l-6 1.2v8.6a2.9 2.9 0 1 1-2-2.7z",
    .zip: "M8.4 3.5h7.2l4.9 4.9v7.2l-4.9 4.9H8.4l-4.9-4.9V8.4zM9.2 9.2v5.6h5.6V9.2z",
    .other: "M6 3.5h8l4 4v13H6zM13 5v3.5h3.5z",
].mapValues { Path(svg: $0) }

/// The address of a picture of what is in the file, if there is one. A version never changes, so what this
/// device has once is good for ever.
func picture(of item: Entry, isLarge: Bool = false) -> ImageRequest? {
    guard !item.isFolder, isLarge ? item.hasLarge : item.hasSmall, let api = try? raff.login.api else { return nil }
    // Others wait until the virus scanner is done, and nobody sees a virus.
    let isReady = item.scan == nil ? raff.login.account?.scansFiles == false : item.scan != .infected
    guard isReady else { return nil }
    let request = api.request(api.at("files/\(item.id)/picture", ["version": item.version, "large": "\(isLarge)"]))
    return ImageRequest(urlRequest: request)
}

/// What is in a file, small. Whatever has no picture shows its icon.
struct Picture: View {
    let item: Entry
    var size: CGFloat = 42
    var isLarge = false

    var body: some View {
        // As small as an icon, a page is only white.
        if let request = item.isPage ? nil : picture(of: item, isLarge: isLarge) {
            LazyImage(request: request) { state in
                if let image = state.image {
                    // Many drawings are black on nothing, so it is white behind them, in the dark too.
                    image.resizable().scaledToFill().background(.white)
                } else if state.error != nil {
                    FileIcon(item, size: size)
                } else {
                    Look.line
                }
            }
            .frame(width: size, height: size).clipShape(.rect(cornerRadius: min(size / 7, 16))).accessibilityHidden(true)
        } else {
            FileIcon(item, size: size)
        }
    }
}
