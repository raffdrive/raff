import Nuke
import NukeUI
import SwiftUI

extension FileIcon {
    init(_ item: Entry, size: CGFloat = 42) { self.init(isFolder: item.isFolder, kind: item.what, size: size) }
}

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
