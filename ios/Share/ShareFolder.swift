import SwiftUI

/// The folders in a folder, straight from the server. Without an ID: the places where files can be.
struct ShareFolder: View {
    let folder: Above
    @Binding var way: [Above]
    let onChosen: (Above) -> Void
    @State private var answer: Answer<[Place]>
    @State private var isNaming = false
    @State private var name = ""
    @State private var trouble: (any Error)?

    private struct Place: Hashable {
        var to: Above
        var icon: String?
    }

    init(folder: Above, way: Binding<[Above]>, onChosen: @escaping (Above) -> Void) {
        (self.folder, _way, self.onChosen) = (folder, way, onChosen)
        _answer = State(initialValue: Answer { try await folder.id.isEmpty ? Self.places() : Self.folders(in: folder.id) })
    }

    var body: some View {
        Group {
            if let places = answer.now {
                if places.isEmpty {
                    Nothing(t("no_folders_here"))
                } else {
                    Groups {
                        ForEach(places, id: \.to.id) { place in
                            NavigationLink(value: place.to) {
                                if let icon = place.icon { RowLabel(icon, place.to.name) } else { FolderLabel(name: place.to.name) }
                            }
                        }
                    }
                }
            } else if let trouble = answer.trouble {
                TroubleNote(error: trouble) { await answer.load() }
            } else {
                Bones {
                    VStack(alignment: .leading, spacing: 24) {
                        ForEach(0..<6, id: \.self) { index in HStack(spacing: 12) { Bone(width: 32, height: 32); Bone(width: 120 + Double(index * 37 % 90)) } }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).padding(32)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top).background(Look.ground)
        .navigationTitle(folder.name).navigationBarTitleDisplayMode(.inline)
        .task { if answer.now == nil { await answer.load() } }
        .toolbar {
            if !folder.id.isEmpty {
                ToolbarItem(placement: .primaryAction) { Button(t("new_folder"), systemImage: Icon.newFolder) { (name, isNaming) = ("", true) } }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if !folder.id.isEmpty {
                VStack(spacing: 8) {
                    if let trouble { Text(explain(trouble)).font(.footnote).foregroundStyle(Look.danger) }
                    MainButton(t("upload_here")) { onChosen(folder) }.disabled(answer.now == nil)
                }
                .padding(16).background(.bar)
            }
        }
        .naming(t("new_folder"), isOn: $isNaming, text: $name, yes: t("create"), addFolder)
    }

    private func addFolder() {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if name.isEmpty { return }
        Task {
            do {
                let new: Added = try await Common.api().post("folders/\(folder.id)/folders", NewFolder(name: name))
                trouble = nil
                way.append(Above(id: new.id, name: name))
                await answer.load()
            } catch { trouble = error }
        }
    }

    private static func places() async throws -> [Place] {
        let api = try Common.api()
        async let drives: [Drive] = api.get("drives")
        async let shared: [Found] = api.get("shared")
        let mine = try await drives.filter { $0.level.may(.edit) }.map {
            $0.isMine ? Place(to: Above(id: $0.folder, name: t("my_files")), icon: Icon.files) : Place(to: Above(id: $0.folder, name: $0.name), icon: Icon.drive)
        }
        return try await mine + shared.filter { $0.isFolder && $0.level.may(.edit) }.map { Place(to: Above(id: $0.id, name: $0.name)) }
    }

    /// Folders come first, so the first part that has a file in it is the last one that matters.
    private static func folders(in id: String) async throws -> [Place] {
        var all: [Place] = []
        var after: String?
        repeat {
            let part: Folder = try await Common.api().get("folders/\(id)", ["after": after, "most": "1000"])
            all += part.items.filter(\.isFolder).map { Place(to: Above(id: $0.id, name: $0.name)) }
            after = part.items.last?.isFolder == true ? part.next : nil
        } while after != nil
        return all
    }
}
