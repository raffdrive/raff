import SwiftUI

enum Question: Hashable { case share, rename, move, copy, tags, versions, details }

/// Something about one file or several that is open over everything else.
struct Asked: Identifiable {
    let id = UUID()
    let items: [Entry]
    let question: Question
    init(_ items: [Entry], _ question: Question) { (self.items, self.question) = (items, question) }
}

struct FileMenuButton: View {
    let items: [Entry]
    var body: some View {
        Menu { FileMenu(items: items) } label: {
            // On the icon and not on the menu, or a list only says "More".
            Image(systemName: Icon.more).accessibilityLabel(t("more", items.first?.name ?? ""))
                .foregroundStyle(Look.mute).frame(width: 44, height: 44).contentShape(.rect)
        }
    }
}

/// Everything that can be done with one file or with several. The same as `entries.ts` on the website.
struct FileMenu: View {
    let items: [Entry]
    var onDone: () -> Void = {}

    var body: some View {
        let one = items.count == 1 ? items[0] : nil
        let mayEdit = items.allSatisfy { $0.level.may(.edit) }
        let isSafe = items.allSatisfy { $0.scan != .infected }
        let isStarred = items.allSatisfy(\.isStarred)
        let hasNoFolder = items.allSatisfy { !$0.isFolder }
        Section {
            if let one, one.level.may(.manage) {
                button("share", Icon.shared) { ask(.share) }
                if one.hasLink { button("copy_link", Icon.link) { raff.actions.copyLink(one) } }
            }
            if hasNoFolder, isSafe { button("send_copy", Icon.send) { raff.actions.send(items) } }
            // Somebody who only got this file has no folder for what is in it.
            if let one, one.isZip, isSafe, mayEdit, one.folder != nil { button("unpack", Icon.unpack) { raff.actions.unpack(one) } }
            if isSafe {
                let isKept = items.allSatisfy { raff.copies.chosen.contains($0.id) }
                // Something in a folder that stays also stays, until the folder does not.
                if isKept || !items.allSatisfy({ raff.copies.staying.contains($0.id) }) {
                    button(isKept ? "keep_not" : "keep", isKept ? Icon.keptNot : Icon.kept) {
                        isKept ? raff.copies.leave(items) : raff.copies.keep(items)
                        onDone()
                    }
                }
            }
        }
        Section {
            if one != nil, mayEdit { button("rename", Icon.rename) { ask(.rename) } }
            if mayEdit { button("move", Icon.move) { ask(.move) } }
            button("copy", Icon.copy) { ask(.copy) }
            button(isStarred ? "unstar" : "star", isStarred ? Icon.unstar : Icon.star) {
                raff.actions.star(items, !isStarred)
                onDone()
            }
            button("tags", Icon.tag) { ask(.tags) }
        }
        if let one {
            Section {
                if !one.isFolder { button("versions", Icon.versions) { ask(.versions) } }
                if one.hasWords {
                    button("similar_files", Icon.similar) {
                        raff.search.names[one.id] = t("similar_to", one.name)
                        raff.open(.search(Wanted(filters: [.like: one.id])))
                    }
                }
                button("details", Icon.about) { ask(.details) }
            }
        }
        if mayEdit {
            Section {
                Button(t("remove_file"), systemImage: Icon.bin, role: .destructive) {
                    raff.actions.remove(items)
                    onDone()
                }
                .tint(Look.danger)
            }
        }
    }

    private func button(_ name: String, _ icon: String, _ action: @escaping () -> Void) -> some View {
        Button(t(name), systemImage: icon, action: action)
    }

    private func ask(_ question: Question) {
        raff.asked = Asked(items, question)
        onDone()
    }
}

/// What somebody asked about a file, wherever they see it.
struct AskedSheet: View {
    let asked: Asked
    @State private var items: [Entry]
    /// Where somebody is while they choose a folder.
    @State private var way: [Above] = []
    @Environment(\.dismiss) private var close
    @Environment(\.dynamicTypeSize) private var size

    init(asked: Asked) {
        self.asked = asked
        _items = State(initialValue: asked.items)
    }

    var body: some View {
        NavigationStack(path: $way) {
            if let item = items.first {
                Group {
                    switch asked.question {
                    case .share: ShareSheet(id: item.id, name: item.name)
                    case .rename: RenameSheet(item: item)
                    case .move: ChooseFolder(title: t("move_title", items.count, items[0].name), yes: t("move_here"), from: item.folder, without: Set(items.map(\.id)), isMove: true) { raff.actions.move(items, to: $0, $1) }
                    case .copy: ChooseFolder(title: t("copy_title", items.count, items[0].name), yes: t("copy_here"), from: item.folder, without: Set(items.map(\.id))) { raff.actions.copy(items, to: $0, $1) }
                    case .tags: TagSheet(items: items)
                    case .versions: VersionSheet(item: item)
                    case .details: DetailSheet(item: item)
                    }
                }
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button(t("close"), systemImage: Icon.close) { close() } } }
            }
        }
        // It begins where the files are, with the way back to every other place.
        .task {
            guard [.move, .copy].contains(asked.question), let folder = asked.items.first?.folder else { return }
            way = await raff.files.wayTo(folder).map { Above(id: $0.id, name: $0.name.isEmpty ? t("my_files") : $0.name) }
        }
        // One of them can change while this is open, for example its tags.
        .task { for await new in raff.files.follow(these: asked.items.map(\.id)) where !new.isEmpty { items = new } }
        .presentationDetents(asked.question == .rename ? [size.isAccessibilitySize ? .medium : .height(220)] : asked.question == .details || asked.question == .versions ? [.medium, .large] : [.large])
    }
}

private struct RenameSheet: View {
    let item: Entry
    @State private var name = ""
    @State private var trouble: String?
    @State private var isBusy = false
    @FocusState private var isTyping: Bool
    @Environment(\.dismiss) private var close

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            // The text before the ending is selected, because that is what somebody changes.
            TextField(t("name"), text: $name).textFieldStyle(.roundedBorder).focused($isTyping).submitLabel(.done)
                .autocorrectionDisabled().onSubmit(go)
            if isBusy { Mosaic(done: 1).modifier(Breathing()) }
            if let trouble { Text(trouble).font(.footnote).foregroundStyle(Look.danger) }
            Spacer()
        }
        .padding(20).navigationTitle(t("rename_title", item.name))
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button(t("rename"), action: go).disabled(isBusy || name.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .onAppear { (name, isTyping) = (item.name, true) }
        .onReceive(NotificationCenter.default.publisher(for: UITextField.textDidBeginEditingNotification)) { note in
            guard let field = note.object as? UITextField, let dot = item.isFolder ? nil : item.name.lastIndex(of: "."), dot > item.name.startIndex else {
                return (note.object as? UITextField)?.selectAll(nil) ?? ()
            }
            let end = field.position(from: field.beginningOfDocument, offset: item.name.utf16.distance(from: item.name.startIndex, to: dot))
            // Only after iOS has put the cursor where it wants.
            Task { field.selectedTextRange = end.flatMap { field.textRange(from: field.beginningOfDocument, to: $0) } }
        }
    }

    private func go() {
        let new = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !new.isEmpty, new != item.name else { return close() }
        if isBusy { return }
        (isBusy, trouble) = (true, nil)
        Task {
            defer { isBusy = false }
            do {
                try await raff.actions.rename(item, new)
                close()
            } catch { trouble = explain(error) }
        }
    }
}
