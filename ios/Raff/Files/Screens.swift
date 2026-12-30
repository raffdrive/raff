import SwiftUI

/// What this device knows of a folder or a list, there in the first frame if it was seen before.
struct Followed<Content: View>: View {
    let id: String
    @ViewBuilder let content: (Listing?, (any Error)?) -> Content
    @State private var listing: Listing?
    @State private var trouble: (any Error)?
    @State private var shownSort: Sort?
    /// It was here and is not any more. The server knows why.
    @State private var losses = 0

    var body: some View {
        let sort = raff.choices.now.sort
        content(shownSort == nil ? raff.files.now(id, sort) : listing, trouble)
            .task(id: [id, sort.rawValue]) {
                do {
                    for try await new in raff.files.follow(id, sort) {
                        if new == nil, shownSort != nil, listing != nil { losses += 1 }
                        // Only what somebody can see moves softly.
                        withAnimation(shownSort == sort && (new?.lines.count ?? 0) < 500 ? .default : nil) { listing = new }
                        shownSort = sort
                    }
                } catch {
                    if !isCancelled(error) { NSLog("%@", "Raff cannot read \(id): \(error)"); trouble = error }
                }
            }
            // Asks the server behind what is shown.
            .task(id: [id, "\(raff.files.isOffline)", "\(losses)"]) {
                while !Task.isCancelled {
                    do {
                        try await raff.files.open(id)
                        trouble = nil
                        return
                    } catch {
                        if isCancelled(error) { return }
                        trouble = error
                        // Without a connection it tries again by itself, until there is one.
                        guard error is URLError else { return }
                        try? await Task.sleep(for: .seconds(3))
                    }
                }
            }
    }
}

struct FolderScreen: View {
    let id: String
    let name: String?
    @State private var picked: Set<String> = []
    @State private var editing = EditMode.inactive
    @State private var wanted: Wanted
    @State private var isSearching = false

    init(id: String, name: String?) {
        (self.id, self.name) = (id, name)
        // From an open folder, the search begins in it.
        _wanted = State(initialValue: name == nil ? Wanted() : Wanted(filters: [.in: id]))
    }

    var body: some View {
        Followed(id: id) { listing, trouble in
            let isGone = [403, 404].contains(trouble.flatMap(statusOf))
            let title = listing?.itself?.name ?? name ?? t("my_files")
            Group {
                if isGone {
                    Nothing(t("folder_gone"))
                } else {
                    let canAdd = listing?.level.may(.edit) == true
                    FileList(listing: listing, trouble: trouble, picked: $picked, refresh: { try? await raff.files.load(id) }) {
                        if name == nil, !raff.search.saved.isEmpty { SavedSearches() }
                    } empty: {
                        Nothing(t("empty_title"), t(canAdd ? "empty_text_add" : "empty_text"))
                    }
                    .overlay(alignment: .bottomTrailing) { if canAdd, !editing.isEditing { AddButton(folder: id) } }
                }
            }
            .modifier(Searching(isOn: $isSearching, wanted: $wanted, title: name == nil ? title : nil, prompt: name == nil ? t("search") : t("search_in", title)))
            .background(Look.paper)
            .navigationTitle(title)
            .onAppear { raff.search.names[id] = title }
            .task { if name == nil { try? await raff.search.load() } }
            .toolbar {
                if !editing.isEditing {
                    ToolbarItemGroup(placement: .topBarTrailing) {
                        if name == nil { BellButton() }
                        if !(isPad && isSearching) { ListButtons(itself: name == nil ? nil : listing?.itself, editing: $editing) }
                    }
                    if name == nil, !(isPad && isSearching) { AccountItem() }
                }
            }
            .modifier(Picking(items: listing?.lines.map(\.item) ?? [], picked: $picked, editing: $editing))
        }
    }
}

/// What is shared with me, what I opened last, what has a star, and what has a public link.
struct ListScreen: View {
    let which: Lists
    @State private var picked: Set<String> = []
    @State private var editing = EditMode.inactive
    @State private var wanted = Wanted()
    @State private var isSearching = false

    var body: some View {
        let (title, none, noneText) = switch which {
        case .shared: (t("shared"), t("empty_shared"), t("empty_shared_text"))
        case .recent: (t("recent"), t("empty_recent"), t("empty_recent_text"))
        case .starred: (t("starred"), t("empty_starred"), t("empty_starred_text"))
        case .links: (t("links"), t("empty_links"), t("empty_links_text"))
        }
        let isMain = which == .shared || which == .recent
        let drives = which == .shared ? raff.files.drives.filter { !$0.isMine } : []
        Followed(id: which.rawValue) { listing, trouble in
            FileList(
                listing: listing, list: which, trouble: trouble, picked: $picked,
                refresh: { try? await raff.files.load(which.rawValue) }
            ) {
                if !drives.isEmpty { Drives(drives: drives) }
            } empty: {
                if drives.isEmpty { Nothing(none, noneText) }
            }
            .modifier(Searching(isOn: $isSearching, wanted: $wanted, title: isMain ? title : nil, prompt: t("search")))
            .background(Look.paper)
            .navigationTitle(title)
            .toolbar {
                if !editing.isEditing {
                    ToolbarItemGroup(placement: .topBarTrailing) {
                        if isMain { BellButton() }
                        if !(isPad && isSearching) { ListButtons(isSorted: which == .shared, editing: $editing) }
                    }
                    if isMain, !(isPad && isSearching) { AccountItem() }
                }
            }
            .modifier(Picking(items: listing?.lines.map(\.item) ?? [], picked: $picked, editing: $editing))
        }
    }

    private struct Drives: View {
        let drives: [Drive]
        var body: some View {
            VStack(alignment: .leading, spacing: 0) {
                Text(t("shared_drives")).font(.subheadline.bold()).foregroundStyle(Look.mute).padding(.vertical, 8)
                    .accessibilityAddTraits(.isHeader)
                ForEach(drives, id: \.id) { drive in
                    Button { raff.open(.folder(id: drive.folder, name: drive.name)) } label: {
                        HStack(spacing: 14) {
                            Image(systemName: Icon.drive).foregroundStyle(Look.accent).frame(width: 42, height: 42).background(Look.soft, in: .rect(cornerRadius: 6))
                            VStack(alignment: .leading, spacing: 2) {
                                Text(drive.name).foregroundStyle(Look.ink).oneLine()
                                Text(t("used_only", Words.size(drive.usedBytes))).font(.footnote).foregroundStyle(Look.mute)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        .padding(.vertical, 10).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 16)
        }
    }
}

/// Everything with one tag.
struct TagScreen: View {
    let id: String
    let name: String
    @State private var picked: Set<String> = []
    @State private var editing = EditMode.inactive

    var body: some View {
        Followed(id: withTag(id)) { listing, trouble in
            FileList(listing: listing, trouble: trouble, picked: $picked, refresh: { try? await raff.files.load(withTag(id)) }) {
            } empty: { Nothing(t("empty_tag")) }
                .background(Look.paper).navigationTitle(name).navigationBarTitleDisplayMode(.inline)
                .toolbar { if !editing.isEditing { ToolbarItem(placement: .topBarTrailing) { ListButtons(editing: $editing) } } }
                .modifier(Picking(items: listing?.lines.map(\.item) ?? [], picked: $picked, editing: $editing))
        }
    }
}

/// What stays on this device, and opens without a connection.
struct KeptScreen: View {
    @State private var items: [Entry]?
    @State private var picked: Set<String> = []

    var body: some View {
        let ids = raff.copies.chosen.sorted()
        let sort = raff.choices.now.sort
        FileList(
            listing: items.map { all in
                Listing(lines: all.sorted(by: sort.isBefore).map { Line(item: $0) }, level: .view, isWhole: true)
            },
            picked: $picked, refresh: { raff.copies.catchUp() }
        ) {
            if raff.copies.coming > 0 {
                Label(t("kept_coming", raff.copies.coming), systemImage: "arrow.down.circle").font(.footnote)
                    .foregroundStyle(Look.mute).padding(12).frame(maxWidth: .infinity)
            }
        } empty: { Nothing(t("empty_kept"), t("empty_kept_text")) }
            .background(Look.paper).navigationTitle(t("kept")).navigationBarTitleDisplayMode(.inline)
            .task(id: ids) { for await new in raff.files.follow(these: ids) { items = new } }
    }
}

extension Copies {
    var about: String? {
        if chosen.isEmpty { return nil }
        return coming > 0 ? t("kept_coming", coming) : Words.size(bytes)
    }
}

/// What somebody should hear about.
struct BellButton: View {
    var body: some View {
        Button { raff.open(.news) } label: {
            Image(systemName: Icon.bell).overlay(alignment: .topTrailing) {
                if raff.files.unseen > 0 { Circle().fill(Look.danger).frame(width: 9, height: 9).offset(x: 2, y: -2) }
            }
        }
        .accessibilityLabel(t("news")).accessibilityValue(raff.files.unseen > 0 ? t("news_new") : "")
    }
}

/// Who is logged in, in the corner of every main place. It leads to the settings.
struct AccountItem: ToolbarContent {
    var body: some ToolbarContent {
        if #available(iOS 26, *) {
            ToolbarSpacer(.fixed, placement: .topBarTrailing)
            ToolbarItem(placement: .topBarTrailing) { button }.sharedBackgroundVisibility(.hidden)
        } else {
            ToolbarItem(placement: .topBarTrailing) { button }
        }
    }

    private var button: some View {
        Button { raff.open(.settings) } label: { Badge(name: raff.login.account?.name ?? "", size: 32) }
            .buttonStyle(.plain).accessibilityLabel(t("settings")).accessibilityValue(raff.login.account?.name ?? "")
    }
}
