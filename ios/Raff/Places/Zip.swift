import SwiftUI

/// A zip looks and works like a folder, but nobody can change what is in it.
struct ZipScreen: View {
    let id: String
    let name: String
    let folder: String
    @State private var zip: Entry?

    var body: some View {
        let answer = raff.answers.inside(id, folder)
        let inside = answer.now
        let sort = raff.choices.now.sort
        let items = inside.map { inside in inside.items.map { entry($0, inside.zip) }.sorted(by: sort.isBefore) }
        List {
            Group {
                if let zip, inside?.mayUnpack == true, folder.isEmpty {
                    Button(t("unpack"), systemImage: Icon.unpack) { raff.actions.unpack(zip) }.foregroundStyle(Look.accent)
                }
                if let items {
                    if items.isEmpty { Nothing(t("empty_title"), t("zip_empty")).listRowSeparator(.hidden) }
                    ForEach(items) { item in
                        Button { open(item, items, isLocked: inside?.items.first { $0.id == item.id.split(separator: "/").last.map(String.init) }?.isLocked == true) } label: {
                            HStack(spacing: 14) {
                                FileIcon(item)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(item.name).foregroundStyle(Look.ink).oneLine()
                                    Text(Words.line([Words.short(item.changedAt), item.isFolder ? nil : Words.size(item.bytes)]))
                                        .font(.footnote).foregroundStyle(Look.mute)
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
                            }
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain).listRowInsets(.init(top: 9, leading: 16, bottom: 9, trailing: 16)).alignmentGuide(.listRowSeparatorLeading) { _ in 72 }
                    }
                    if inside?.isWhole == false { Text(t("zip_more")).font(.footnote).foregroundStyle(Look.mute) }
                } else if let trouble = answer.trouble {
                    TroubleNote(error: trouble) { await answer.load() }.listRowSeparator(.hidden)
                } else { RowBones().listRowInsets(.init()).listRowSeparator(.hidden) }
            }
            .listRowBackground(Look.paper).listRowSeparatorTint(Look.line)
        }
        .listStyle(.plain).scrollContentBackground(.hidden).background(Look.paper).navigationTitle(name).navigationBarTitleDisplayMode(.inline)
        .toolbar { if let zip { ToolbarItem(placement: .primaryAction) { FileMenuButton(items: [zip]) } } }
        .pulls { await answer.load() }.task(id: raff.files.isOffline) { await answer.load() }
        .task { for await some in raff.files.follow(these: [id]) { zip = some.first } }
    }

    private func open(_ item: Entry, _ items: [Entry], isLocked: Bool) {
        if item.isFolder {
            raff.open(.zip(id: id, name: item.name, folder: item.id))
        } else if isLocked {
            raff.notices.tell(t("zip_locked", name))
        } else {
            raff.viewing = Viewing(items: items.filter { !$0.isFolder }, first: item.id, isInside: true)
        }
    }

    /// As a line of any other folder. Nobody can change it, so there is not much to know.
    private func entry(_ it: ZipItem, _ zip: Item) -> Entry {
        Entry(
            // The way to it on the server, so everything that asks for a file finds this one too.
            id: it.isFolder ? it.id : "\(zip.id)/inside/files/\(it.id)", name: it.name, place: placeOf(it.name), isFolder: it.isFolder,
            folder: nil, drive: "", level: .view, bytes: it.bytes, changedAt: date(it.changedAt ?? zip.changedAt), changedBy: nil,
            // What the scanner said about the zip counts for everything in it.
            version: zip.version, kind: nil, scan: zip.scan, hasSmall: false, hasLarge: false, hasLink: false, isStarred: false,
            sharedWith: 0, tags: "")
    }
}
