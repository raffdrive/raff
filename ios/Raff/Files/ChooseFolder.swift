import SwiftUI

/// Where something should go. It begins where the files are, or at the places where files can be.
struct ChooseFolder: View {
    let title: String
    let yes: String
    var from: String?
    /// They cannot go into themselves.
    var without: Set<String> = []
    var isMove = false
    /// Somebody may still have a question about it.
    var closes = true
    let onChosen: (_ folder: String, _ name: String) -> Void
    @Environment(\.dismiss) private var close

    var body: some View {
        // The way has a stack of its own inside the sheet, so back leads one folder up.
        Groups {
            Section {
                ForEach(raff.files.drives.filter { $0.level.may(.edit) }, id: \.id) { drive in
                    NavigationLink(value: Above(id: drive.folder, name: drive.isMine ? t("my_files") : drive.name)) {
                        RowLabel(drive.isMine ? Icon.files : Icon.drive, drive.isMine ? t("my_files") : drive.name)
                    }
                }
            }
            SharedFolders(without: without)
        }
        .navigationDestination(for: Above.self) { folder in
            Inside(folder: folder, yes: yes, from: isMove ? from : nil, without: without) {
                onChosen($0, $1)
                if closes { close() }
            }
        }
        .navigationTitle(title).navigationBarTitleDisplayMode(.inline)
    }

    private struct SharedFolders: View {
        let without: Set<String>
        @State private var lines: [Line] = []
        var body: some View {
            Section {
                ForEach(lines) { line in
                    NavigationLink(value: Above(id: line.id, name: line.item.name)) { FolderLabel(name: line.item.name) }
                }
            } header: {
                Text(lines.isEmpty ? "" : t("shared")).task {
                    do {
                        for try await listing in raff.files.follow("shared", .name) {
                            lines = listing?.lines.filter { $0.item.isFolder && $0.item.level.may(.edit) && !without.contains($0.id) } ?? []
                        }
                    } catch {} // Their own folders are above it, so there is always something to choose.
                }
            }
        }
    }

    private struct Inside: View {
        let folder: Above
        let yes: String
        let from: String?
        let without: Set<String>
        let onChosen: (String, String) -> Void
        @State private var isNaming = false
        @State private var name = ""

        var body: some View {
            Followed(id: folder.id) { listing, trouble in
                let folders = listing?.lines.filter { $0.item.isFolder && !without.contains($0.id) }
                Group {
                    if let folders, !folders.isEmpty {
                        Groups {
                            ForEach(folders) { line in
                                NavigationLink(value: Above(id: line.id, name: line.item.name)) { FolderLabel(name: line.item.name) }
                            }
                        }
                    } else if folders != nil {
                        Nothing(t("no_folders_here"))
                    } else if let trouble {
                        TroubleNote(error: trouble) { try? await raff.files.load(folder.id) }
                    } else {
                        ScrollView { RowBones() }
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top).background(Look.ground).navigationTitle(folder.name).navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .primaryAction) {
                        Button(t("new_folder"), systemImage: Icon.newFolder) { (name, isNaming) = ("", true) }
                            .disabled(listing?.level.may(.edit) != true)
                    }
                }
                .safeAreaInset(edge: .bottom) {
                    let why = folder.id == from ? t("is_here_already") : listing?.level.may(.edit) == false ? t("may_not_add") : nil
                    VStack(spacing: 8) {
                        if let why { Text(why).font(.footnote).foregroundStyle(Look.mute) }
                        MainButton(yes) { onChosen(folder.id, folder.name) }.disabled(why != nil || listing == nil)
                    }
                    .padding(16).background(.bar)
                }
                .naming(t("new_folder"), isOn: $isNaming, text: $name, yes: t("create")) { raff.actions.addFolder(name, in: folder.id) }
            }
        }
    }
}

struct FolderLabel: View {
    let name: String
    var body: some View {
        HStack(spacing: 12) {
            FileIcon(isFolder: true, kind: .other, size: 32)
            Text(name).foregroundStyle(Look.ink).lineLimit(1)
        }
    }
}

extension Actions {
    func addFolder(_ name: String, in folder: String) {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        Task {
            do { _ = try await raff.notices.tellWhile(name) { try await raff.files.addFolder(folder, name) } } catch { raff.notices.tell(explain(error)) }
        }
    }
}
