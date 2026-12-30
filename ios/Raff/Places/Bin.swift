import SwiftUI

extension Drive {
    var title: String { isMine ? t("my_files") : name }
}

/// Which drive a screen is about.
struct DrivePicker: View {
    let title: String
    let drives: [Drive]
    @Binding var chosen: String?
    var body: some View {
        if drives.count > 1 {
            Picker(title, selection: Binding { chosen ?? drives.first(where: \.isMine)?.id ?? "" } set: { chosen = $0 }) {
                ForEach(drives, id: \.id) { Text($0.title).tag($0.id) }
            }
        }
    }
}

extension Files {
    /// Those that somebody may change something in.
    var mine: [Drive] { drives.filter { $0.level.may(.edit) } }
}

/// What was deleted. Every drive has its own bin, for everybody who may delete something there.
struct BinScreen: View {
    @State private var chosen: String?
    @State private var picked: Set<String> = []
    @State private var editing = EditMode.inactive
    @State private var ending: [TrashItem] = []
    @State private var isEnding = false
    @State private var isEmptying = false

    init(drive: String?) { _chosen = State(initialValue: drive) }

    var body: some View {
        let drives = raff.files.mine
        let drive = drives.first { chosen == nil ? $0.isMine : $0.id == chosen }
        let answer = drive.map { raff.answers.bin($0.id) }
        let mayEnd = drive?.level.may(.manage) == true
        lines(drives, drive, answer, mayEnd)
            .environment(\.editMode, $editing)
            .navigationTitle(t("trash")).navigationBarTitleDisplayMode(.inline)
            .toolbar(editing.isEditing ? .hidden : .automatic, for: .tabBar)
            .toolbar { tools(answer, mayEnd) }
            .pulls { await answer?.load() }
            .task(id: drive?.id) { await answer?.load() }
            .confirmationDialog(t("delete_title", ending.count, ending.first?.name ?? ""), isPresented: $isEnding, titleVisibility: .visible) {
                Button(t("delete"), role: .destructive) { if let answer { end(ending, answer) } }
            } message: { Text(t("delete_text")) }
            .confirmationDialog(t("trash_empty_title"), isPresented: $isEmptying, titleVisibility: .visible) {
                Button(t("trash_empty"), role: .destructive) { if let drive, let answer { empty(drive, answer) } }
            } message: { Text(t("trash_empty_text")) }
    }

    /// There is nothing to open here, so a press shows what can be done.
    @ViewBuilder private func row(_ item: TrashItem, _ drive: Drive, _ answer: Answer<Trash>, _ mayEnd: Bool) -> some View {
        if editing.isEditing {
            BinRow(item: item, drive: drive).contentShape(.rect)
        } else {
            Menu { actions(item, answer, mayEnd) } label: {
                HStack {
                    BinRow(item: item, drive: drive).frame(maxWidth: .infinity, alignment: .leading)
                    Image(systemName: Icon.more).foregroundStyle(Look.mute).frame(width: 32, height: 44)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
        }
    }

    private func empty(_ drive: Drive, _ answer: Answer<Trash>) {
        work {
            try await raff.login.api.patient(minutes: 5).tell("DELETE", "drives/\(drive.id)/trash")
            await answer.load()
        }
    }

    private func lines(_ drives: [Drive], _ drive: Drive?, _ answer: Answer<Trash>?, _ mayEnd: Bool) -> some View {
        let bin = answer?.now
        return Groups(picked: $picked) {
            Section {
                DrivePicker(title: t("trash_of"), drives: drives, chosen: $chosen)
                if let bin, !bin.items.isEmpty {
                    Text(t("trash_text", bin.days)).font(.subheadline).foregroundStyle(Look.mute)
                    if mayEnd { Button(t("trash_empty"), role: .destructive) { isEmptying = true } }
                }
            }
            .selectionDisabled()
            if let bin, let answer, let drive {
                Section {
                    ForEach(bin.items, id: \.id) { item in
                        row(item, drive, answer, mayEnd)
                            .contextMenu { actions(item, answer, mayEnd) }
                            .swipeActions(edge: .leading) { Button(t("restore"), systemImage: Icon.restore) { bringBack([item], answer) }.tint(Look.button) }
                            .swipeActions(edge: .trailing) {
                                if mayEnd { Button(t("delete"), systemImage: Icon.bin) { (ending, isEnding) = ([item], true) }.tint(Look.dangerFill) }
                            }
                    }
                    if bin.next != nil { RowBones(count: 2).listRowInsets(.init()).task(id: bin.next) { await more(answer, drive.id) } }
                }
                if bin.items.isEmpty {
                    Nothing(t("empty_trash"), t("empty_trash_text", bin.days)).listRowBackground(Color.clear)
                }
            } else if let trouble = answer?.trouble {
                TroubleNote(error: trouble) { await answer?.load() }.listRowBackground(Color.clear)
            } else { RowBones(count: 8).listRowInsets(.init()) }
        }
    }

    @ToolbarContentBuilder private func tools(_ answer: Answer<Trash>?, _ mayEnd: Bool) -> some ToolbarContent {
        let items = answer?.now?.items ?? []
        let chosen = items.filter { picked.contains($0.id) }
        ToolbarItem(placement: .primaryAction) {
            if !items.isEmpty {
                Button(t(editing.isEditing ? "cancel" : "pick")) { withAnimation { (editing, picked) = (editing.isEditing ? .inactive : .active, []) } }
            }
        }
        if editing.isEditing, let answer {
            ToolbarItemGroup(placement: .bottomBar) {
                Button(t("restore")) { bringBack(chosen, answer); editing = .inactive }.disabled(chosen.isEmpty)
                Spacer()
                Text(t("selected", chosen.count)).font(.subheadline).foregroundStyle(Look.mute)
                Spacer()
                Button(t("delete"), role: .destructive) { (ending, isEnding) = (chosen, true) }.disabled(chosen.isEmpty || !mayEnd)
            }
        }
    }

    @ViewBuilder private func actions(_ item: TrashItem, _ answer: Answer<Trash>, _ mayEnd: Bool) -> some View {
        Button(t("restore"), systemImage: Icon.restore) { bringBack([item], answer) }
        if mayEnd { Button(t("delete"), systemImage: Icon.bin, role: .destructive) { (ending, isEnding) = ([item], true) } }
    }

    private func more(_ answer: Answer<Trash>, _ drive: String) async {
        while !Task.isCancelled, let next = answer.now?.next {
            do {
                var more = try await raff.answers.binAfter(drive, next)
                // Somebody else can have brought it meanwhile.
                guard let now = answer.now, now.next == next else { return }
                more.items = now.items + more.items
                return answer.set(more)
            } catch { try? await Task.sleep(for: .seconds(3)) }
        }
    }

    private func without(_ gone: Set<String>, _ answer: Answer<Trash>) {
        guard var bin = answer.now else { return }
        bin.items.removeAll { gone.contains($0.id) }
        withAnimation { answer.set(bin) }
    }

    /// They go out of the list at once.
    private func bringBack(_ items: [TrashItem], _ answer: Answer<Trash>) {
        without(Set(items.map(\.id)), answer)
        Task {
            var names: [String] = []
            var trouble: (any Error)?
            for item in items {
                do { names.append(try await raff.actions.bringBack(item.id).name) } catch { trouble = error }
            }
            if let trouble { raff.notices.tell(explain(trouble)) } else if let first = names.first { raff.notices.tell(t("restored", names.count, first)) }
            await answer.load()
            try? await raff.files.askNow()
        }
    }

    private func end(_ items: [TrashItem], _ answer: Answer<Trash>) {
        editing = .inactive
        work {
            defer { Task { await answer.load() } }
            for item in items {
                try await raff.login.api.tell("DELETE", "trash/\(item.id)")
                without([item.id], answer)
            }
        }
    }
}

private struct BinRow: View {
    let item: TrashItem
    let drive: Drive
    var body: some View {
        let place = item.folder.map { $0.isEmpty ? drive.title : $0 }
        let about = Words.line([item.isFolder ? nil : Words.size(item.bytes), place, Words.short(date(item.trashedAt))])
        HStack(spacing: 14) {
            FileIcon(isFolder: item.isFolder, kind: kindOf(item.name, item.fileKind), size: 38)
            VStack(alignment: .leading, spacing: 2) {
                Text(item.name).oneLine().foregroundStyle(Look.ink)
                Text(about).font(.footnote).oneLine().foregroundStyle(Look.mute)
            }
        }
    }
}
