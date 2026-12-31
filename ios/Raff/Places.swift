import SwiftUI

enum Tab: Hashable, CaseIterable { case files, shared, recent, more }

/// Where somebody can be, besides the four main places.
enum Place: Hashable {
    /// The name is there before anything is known about the folder.
    case folder(id: String, name: String)
    case list(Lists)
    /// A zip, or a folder in it: its way ends with "/".
    case zip(id: String, name: String, folder: String)
    case search(Wanted)
    case bin(drive: String?)
    case storage, tags, kept, photos, news, settings, devices
    case tag(id: String, name: String)
}

/// The frame around everything: the main places, and whatever goes on right now.
struct Places: View {
    var body: some View {
        @Bindable var raff = raff
        // Read here and not in the binding: the page only looks again after what it read itself has changed.
        let asked = raff.viewing == nil ? raff.asked : nil
        TabView(selection: Binding { raff.tab } set: { new in
            // A second press on the same place goes back to its beginning.
            if new == raff.tab { raff.ways[new] = [] }
            raff.tab = new
        }) {
            Way(.files) { FolderScreen(id: raff.login.account?.folder ?? "", name: nil) }
                .tabItem { Label(t("files"), systemImage: Icon.files) }.tag(Tab.files)
            Way(.shared) { ListScreen(which: .shared) }
                .tabItem { Label(t("shared_short"), systemImage: Icon.shared) }.tag(Tab.shared)
            Way(.recent) { ListScreen(which: .recent) }
                .tabItem { Label(t("recent"), systemImage: Icon.recent) }.tag(Tab.recent)
            Way(.more) { MoreScreen() }
                .tabItem { Label(t("more_places"), systemImage: Icon.places) }.tag(Tab.more)
        }
        .tint(Look.accent)
        .modifier(GoingCapsule()).modifier(AroundUploads())
        .fullScreenCover(item: $raff.viewing) { Viewer(viewing: $0) }
        .sheet(item: Binding { asked } set: { raff.asked = $0 }) { AskedSheet(asked: $0).sheeted() }
        // The list of news is there before somebody opens it.
        .task(id: raff.files.unseen) { await raff.answers.news().load() }
    }
}

/// One of the main places, with the way into it.
private struct Way<Content: View>: View {
    let tab: Tab
    @ViewBuilder let content: Content
    @State private var below = 0.0

    init(_ tab: Tab, @ViewBuilder content: () -> Content) { (self.tab, self.content) = (tab, content()) }

    var body: some View {
        NavigationStack(path: Binding { raff.ways[tab, default: []] } set: { raff.ways[tab] = $0 }) {
            content.safeAreaPadding(.bottom, below)
                .navigationDestination(for: Place.self, destination: { screen($0).safeAreaPadding(.bottom, below) })
        }
        // It stays where it is when somebody goes on, and nothing hides behind it.
        .overlay(alignment: .bottom) {
            if !GoingCapsule.isThere {
                GoingLines().onGeometryChange(for: Double.self) { $0.size.height } action: { new in withAnimation(.snappy) { below = new } }
            }
        }
    }

    @ViewBuilder private func screen(_ place: Place) -> some View {
        switch place {
        case .folder(let id, let name): FolderScreen(id: id, name: name)
        case .list(let which): ListScreen(which: which)
        case .zip(let id, let name, let folder): ZipScreen(id: id, name: name, folder: folder)
        case .search(let wanted): SearchScreen(first: wanted)
        case .bin(let drive): BinScreen(drive: drive)
        case .storage: StorageScreen()
        case .tags: TagsScreen()
        case .tag(let id, let name): TagScreen(id: id, name: name)
        case .kept: KeptScreen()
        case .photos: PhotoScreen()
        case .news: NewsScreen()
        case .settings: SettingsScreen()
        case .devices: DevicesScreen()
        }
    }
}

/// What goes on right now: a strip on the bar at the bottom, one line for each.
private struct GoingLines: View {
    var body: some View {
        VStack(spacing: 0) {
            NoticeBar()
            if let trouble { TroubleLine(text: trouble).padding(.vertical, 8).background(.bar) }
            UploadLine()
        }
        .animation(.snappy, value: raff.files.isOffline).animation(.snappy, value: raff.uploads.hasLine)
    }
}

/// What is wrong with the way to the server, if anything is.
private var trouble: String? { raff.login.isTooOld != nil ? t("server_too_old") : raff.files.isOffline ? t("offline") : nil }

private struct TroubleLine: View {
    let text: String
    var body: some View {
        Label(text, systemImage: Icon.offline).font(.footnote).foregroundStyle(Look.mute).frame(maxWidth: .infinity).padding(.horizontal, 16)
    }
}

/// Under glass the bar at the bottom floats, and iOS has a capsule above it for what goes on. It has room for one thing.
private struct GoingCapsule: ViewModifier {
    static var isThere: Bool {
        #if compiler(>=6.2) && !targetEnvironment(macCatalyst)
        if #available(iOS 26.1, *) { return true }
        #endif
        return false
    }

    func body(content: Content) -> some View {
        #if compiler(>=6.2) && !targetEnvironment(macCatalyst)
        if #available(iOS 26.1, *) {
            content.tabViewBottomAccessory(isEnabled: raff.notices.shown != nil || raff.uploads.hasLine || trouble != nil) {
                if let notice = raff.notices.shown {
                    NoticeText(notice: notice, isSmall: true)
                } else if raff.uploads.hasLine {
                    UploadLine(isSmall: true)
                } else if let trouble { TroubleLine(text: trouble).lineLimit(2) }
            }
        } else { content }
        #else
        content
        #endif
    }
}

/// Everything that has no place of its own in the bar.
struct MoreScreen: View {
    var body: some View {
        Groups {
            Section {
                NavigationLink(value: Place.photos) { RowLabel(Icon.photos, t("photos"), raff.photos.about) }
                NavigationLink(value: Place.kept) { RowLabel(Icon.kept, t("kept"), raff.copies.about) }
            }
            Section {
                NavigationLink(value: Place.list(.starred)) { RowLabel(Icon.star, t("starred")) }
                NavigationLink(value: Place.tags) { RowLabel(Icon.tag, t("tags")) }
                NavigationLink(value: Place.list(.links)) { RowLabel(Icon.link, t("links")) }
                NavigationLink(value: Place.bin(drive: nil)) { RowLabel(Icon.bin, t("trash")) }
            }
            Section {
                NavigationLink(value: Place.settings) { RowLabel(Icon.settings, t("settings")) }
                if let account = raff.login.account, account.isAdmin {
                    Link(destination: account.address.appending(path: "admin")) {
                        HStack {
                            RowLabel(Icon.admin, t("admin"))
                            Spacer()
                            Image(systemName: Icon.website).foregroundStyle(Look.mute).accessibilityHidden(true)
                        }
                    }
                    .foregroundStyle(Look.ink)
                }
            }
        }
        .navigationTitle(t("more_places")).toolbar {
            ToolbarItem(placement: .topBarTrailing) { BellButton() }
            AccountItem()
        }
    }
}
