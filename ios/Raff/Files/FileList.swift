import SwiftUI

/// The files of a folder or a list, as lines or as tiles. As long as nothing is known it is a skeleton, and
/// everything around it is there already.
struct FileList<Above: View, Empty: View>: View {
    let listing: Listing?
    var list: Lists?
    var trouble: (any Error)?
    var arounds: [String: [String]] = [:]
    var marks: [String: Mark] = [:]
    @Binding var picked: Set<String>
    let refresh: () async -> Void
    @ViewBuilder let above: Above
    @ViewBuilder let empty: Empty
    @Environment(\.editMode) private var editing

    private var isPicking: Bool { editing?.wrappedValue.isEditing == true }

    var body: some View {
        Group {
            if let lines = listing?.lines, !lines.isEmpty {
                if raff.choices.now.isTiles { tiles(lines) } else { rows(lines) }
            } else {
                ScrollView {
                    above
                    if let listing, listing.isWhole {
                        empty
                    } else if let trouble {
                        TroubleNote(error: trouble, again: refresh)
                    } else if raff.choices.now.isTiles {
                        TileBones()
                    } else {
                        RowBones()
                    }
                }
            }
        }
        .pulls(refresh)
        // Folders that somebody can see now, they may open next.
        .task(id: listing?.lines.first?.id) {
            try? await Task.sleep(for: .milliseconds(300))
            await raff.files.prepare(listing?.lines.lazy.filter(\.item.isFolder).prefix(12).map(\.id) ?? [])
        }
    }

    private func rows(_ lines: [Line]) -> some View {
        List(selection: $picked) {
            above.listRowInsets(.init()).listRowSeparator(.hidden).listRowBackground(Look.paper)
            ForEach(lines) { line in
                FileRow(line: line, list: list, around: arounds[line.id]) { press(line, lines) }
                    .listRowInsets(.init(top: 9, leading: 16, bottom: 9, trailing: 6))
                    .listRowBackground(Look.paper).listRowSeparatorTint(Look.line)
                    .alignmentGuide(.listRowSeparatorLeading) { _ in 72 }
                    .contextMenu { FileMenu(items: [line.item]) }
                    .swipeActions(edge: .trailing) {
                        if line.item.level.may(.edit) {
                            Button(t("remove_file"), systemImage: Icon.bin, role: .destructive) { raff.actions.remove([line.item]) }.tint(Look.dangerFill)
                        }
                    }
                    .swipeActions(edge: .leading) {
                        let isStarred = line.item.isStarred
                        Button(t(isStarred ? "unstar" : "star"), systemImage: isStarred ? Icon.unstar : Icon.star) {
                            raff.actions.star([line.item], !isStarred)
                        }
                        .tint(Look.goldFill)
                    }
            }
            if listing?.isWhole == false {
                RowBones(count: 3).listRowInsets(.init()).listRowSeparator(.hidden).listRowBackground(Look.paper)
            }
            // The last line can be moved away from under the yellow button.
            Color.clear.frame(height: 72).listRowSeparator(.hidden).listRowBackground(Look.paper)
        }
        .listStyle(.plain).scrollContentBackground(.hidden).background(Look.paper).environment(\.defaultMinListRowHeight, 1)
    }

    private func tiles(_ lines: [Line]) -> some View {
        ScrollView {
            above
            let first = lines.firstIndex { !$0.item.isFolder } ?? lines.count
            // Files begin on a line of their own.
            ForEach([Array(lines[..<first]), Array(lines[first...])].filter { !$0.isEmpty }, id: \.first) { some in
                LazyVGrid(columns: tileColumns, spacing: 8) {
                    ForEach(some) { line in
                        FileTile(line: line, list: list, isPicked: picked.contains(line.id)) { press(line, lines) }
                            .contextMenu { FileMenu(items: [line.item]) }
                    }
                }
                .padding(.horizontal, 12).padding(.bottom, 8)
            }
            if listing?.isWhole == false { TileBones() }
            Color.clear.frame(height: 72)
        }
    }

    /// A folder opens in its place, and a file on top of everything.
    private func press(_ line: Line, _ lines: [Line]) {
        let item = line.item
        if isPicking {
            picked.formSymmetricDifference([item.id])
        } else if item.isFolder {
            raff.open(.folder(id: item.id, name: item.name))
        } else if item.isZip && item.scan != .infected {
            raff.files.wasOpened(item.id)
            raff.open(.zip(id: item.id, name: item.name, folder: ""))
        } else {
            raff.view(item, among: lines.map(\.item), marks: marks)
        }
    }
}

extension Level {
    /// Everything that a lower one may.
    func may(_ least: Level) -> Bool {
        let order: [Level] = [.unknown, .view, .edit, .manage, .owner]
        return order.firstIndex(of: self) ?? 0 >= order.firstIndex(of: least) ?? 0
    }
}

/// One press between a list and tiles, and a menu with everything else about this screen.
struct ListButtons: View {
    /// The folder that is open, if there is something to do with it.
    var itself: Entry?
    var isSorted = true
    @Binding var editing: EditMode

    var body: some View {
        @Bindable var choices = raff.choices
        let isTiles = choices.now.isTiles
        Button(t(isTiles ? "view_list" : "view_tiles"), systemImage: isTiles ? Icon.list : Icon.tiles) { choices.now.isTiles.toggle() }
        Menu {
            Button(t("pick"), systemImage: "checkmark.circle") { withAnimation { editing = .active } }
            if isSorted {
                Picker(t("sort_by"), selection: $choices.now.sort) {
                    Text(t("sort_name")).tag(Sort.name)
                    Text(t("sort_newest")).tag(Sort.newest)
                    Text(t("sort_oldest")).tag(Sort.oldest)
                    Text(t("sort_largest")).tag(Sort.largest)
                }
                .pickerStyle(.menu)
            }
            if let itself { FileMenu(items: [itself]) }
        } label: {
            Image(systemName: "ellipsis.circle").accessibilityLabel(itself.map { t("more", $0.name) } ?? t("more_places"))
        }
    }
}

/// While somebody picks files, the bars say how many, and what can be done with all of them.
struct Picking: ViewModifier {
    let items: [Entry]
    @Binding var picked: Set<String>
    @Binding var editing: EditMode

    func body(content: Content) -> some View {
        let chosen = items.filter { picked.contains($0.id) }
        content
            .environment(\.editMode, $editing)
            .toolbar(editing.isEditing ? .hidden : .automatic, for: .tabBar)
            .toolbar {
                if editing.isEditing {
                    ToolbarItem(placement: .cancellationAction) {
                        let isAll = chosen.count == items.count
                        Button(t(isAll ? "unselect" : "select_all")) { picked = isAll ? [] : Set(items.map(\.id)) }
                    }
                    ToolbarItem(placement: .confirmationAction) { Button(t("cancel"), action: end) }
                    ToolbarItemGroup(placement: .bottomBar) {
                        let mayEdit = !chosen.isEmpty && chosen.allSatisfy { $0.level.may(.edit) }
                        Button(t("move"), systemImage: Icon.move) { raff.asked = Asked(chosen, .move); end() }.disabled(!mayEdit)
                        Spacer()
                        Text(t("selected", chosen.count)).font(.subheadline).foregroundStyle(Look.mute)
                        Spacer()
                        Button(t("remove_file"), systemImage: Icon.bin) { raff.actions.remove(chosen); end() }.disabled(!mayEdit)
                        Menu {
                            FileMenu(items: chosen, onDone: end)
                        } label: { Image(systemName: Icon.more).accessibilityLabel(t("more_places")) }.disabled(chosen.isEmpty)
                    }
                }
            }
            .onChange(of: items.isEmpty) { if items.isEmpty { end() } }
    }

    private func end() { withAnimation { (editing, picked) = (.inactive, []) } }
}
