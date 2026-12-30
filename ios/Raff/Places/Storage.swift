import SwiftUI

/// What takes the space of a drive, the biggest first.
struct StorageScreen: View {
    @State private var chosen: String?
    @State private var isFolders = false
    @State private var picked: Set<String> = []
    @State private var editing = EditMode.inactive
    /// How the found ones are now. What is missing is gone.
    @State private var live: [String: Entry]?

    var body: some View {
        let drives = raff.files.mine
        let drive = drives.first { chosen == nil ? $0.isMine : $0.id == chosen }
        let answer = drive.map { raff.answers.storage($0.id) }
        let parts = answer?.now
        let rows = parts.map { lines(isFolders ? $0.folders : $0.files) }
        FileList(
            listing: rows.map { Listing(lines: $0, level: drive?.level ?? .view, isWhole: true) }, list: .links,
            trouble: answer?.trouble, picked: $picked, refresh: { await answer?.load() }
        ) {
            VStack(alignment: .leading, spacing: 12) {
                DrivePicker(title: t("storage_of"), drives: drives, chosen: $chosen)
                if let drive, parts != nil || answer?.trouble == nil { Parts(drive: drive, parts: parts) }
                Text(t("storage_biggest")).font(.subheadline).foregroundStyle(Look.mute)
                Picker(t("storage_biggest"), selection: $isFolders) {
                    Text(t("files")).tag(false)
                    Text(t("folders")).tag(true)
                }
                .pickerStyle(.segmented)
            }
            .padding(16)
        } empty: { Nothing(t(isFolders ? "empty_storage_folders" : "empty_storage")) }
            .background(Look.paper).navigationTitle(t("storage")).navigationBarTitleDisplayMode(.inline)
            .toolbar { if !editing.isEditing { ToolbarItem(placement: .topBarTrailing) { ListButtons(isSorted: false, editing: $editing) } } }
            .modifier(Picking(items: rows?.map(\.item) ?? [], picked: $picked, editing: $editing))
            .task(id: drive?.id) { await answer?.load() }
            .task(id: parts) {
                guard let found = parts.map({ $0.files + $0.folders }) else { return }
                // How much is in a folder is only of interest here.
                await raff.files.keep(found.map { var it = Entry($0); if it.isFolder { it.bytes = 0 }; return it })
                for await some in raff.files.follow(these: found.map(\.id)) {
                    let before = live
                    live = Dictionary(some.map { ($0.id, $0) }) { $1 }
                    // Something of it is gone. Once the server knows it too, it says what is left.
                    if let before, before.count > some.count {
                        try? await Task.sleep(for: .seconds(1))
                        await answer?.load()
                    }
                }
            }
    }

    private func lines(_ found: [Found]) -> [Line] {
        found.compactMap { one in
            guard var item = live == nil ? Entry(one) : live?[one.id] else { return nil }
            item.bytes = one.bytes
            let listed = Listed(list: "storage", position: 0, item: one.id, folderName: one.folder?.name, sharedBy: nil, openedAt: nil, hasPassword: false, expiresAt: nil, opened: 0)
            return Line(item: item, listed: listed)
        }
    }

    /// All of it as one bar: what is used by what, and what is free.
    private struct Parts: View {
        let drive: Drive
        let parts: StorageParts?

        var body: some View {
            VStack(alignment: .leading, spacing: 10) {
                if let parts {
                    let used = parts.usedBytes, limit = drive.limitBytes
                    let pieces = [(t("files"), parts.fileBytes, Look.accent), (t("old_versions"), parts.versionBytes, Look.second), (t("trash"), parts.trashBytes, Look.mute)]
                    // Somebody can be above their limit.
                    let free = limit.map { max($0 - used, 0) }
                    Text(limit.map { t("used_of", Words.size(used), Words.size($0)) } ?? t("used_only", Words.size(used))).font(.headline).foregroundStyle(Look.ink)
                    GeometryReader { room in
                        HStack(spacing: 2) {
                            let whole = Double(max(limit ?? 0, used, 1))
                            ForEach(pieces.filter { $0.1 > 0 }, id: \.0) { _, bytes, colour in
                                // Also the smallest one can be seen.
                                colour.frame(width: max(4, room.size.width * Double(bytes) / whole - 2))
                            }
                            Spacer(minLength: 0)
                        }
                    }
                    .frame(height: 12).background(Look.track).clipShape(.capsule).accessibilityHidden(true)
                    ForEach(pieces, id: \.0) { name, bytes, colour in piece(name, bytes, colour) }
                    if let free { piece(t("storage_free"), free, Look.track) }
                    if parts.trashBytes > 0 {
                        Button(t("trash_empty")) { raff.open(.bin(drive: drive.id)) }.foregroundStyle(Look.accent)
                    }
                    let hints = [parts.versionBytes > 0 ? t("old_versions_text") : nil, parts.trashBytes > 0 ? t("storage_trash_text") : nil].compactMap { $0 }
                    if !hints.isEmpty { Text(hints.joined(separator: " ")).font(.footnote).foregroundStyle(Look.mute) }
                } else {
                    Bones {
                        VStack(alignment: .leading, spacing: 14) {
                            Bone(width: 180, height: 18)
                            Bone(height: 12)
                            ForEach(0..<3, id: \.self) { _ in Bone(width: 220, height: 14) }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
            .buttonStyle(.plain).padding(16).background(Look.panel, in: .rect(cornerRadius: 14))
        }

        private func piece(_ name: String, _ bytes: Int, _ colour: Color) -> some View {
            HStack(spacing: 10) {
                RoundedRectangle(cornerRadius: 3).fill(colour).frame(width: 12, height: 12).accessibilityHidden(true)
                Text(name).foregroundStyle(Look.ink)
                Spacer()
                Text(Words.size(bytes)).foregroundStyle(Look.mute)
            }
            .font(.subheadline).accessibilityElement(children: .combine)
        }
    }
}
