import SwiftUI

/// Above my files: they open like a folder, and what is in them is always up to date.
struct SavedSearches: View {
    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach(raff.search.saved, id: \.id) { one in
                    Button { raff.open(.search(Wanted.of(one.filters))) } label: {
                        Label(one.name, systemImage: Icon.saveSearch).fontWeight(.semibold).foregroundStyle(Look.ink).lineLimit(1)
                            .padding(.horizontal, 14).frame(minHeight: 44).background(Look.panel, in: .rect(cornerRadius: 10))
                    }
                    .buttonStyle(.plain).modifier(SavedMenu(one: one))
                }
            }
            .font(.subheadline).padding(.horizontal, 16).padding(.vertical, 8)
        }
        .scrollIndicators(.hidden)
    }
}

/// In an empty search there is room for all of them.
struct SavedList: View {
    @Binding var wanted: Wanted
    var body: some View {
        let some = raff.search.saved
        Section {
            if some.isEmpty { Nothing(t("search_hint")).listRowSeparator(.hidden) }
            ForEach(some, id: \.id) { one in
                Button { wanted = Wanted.of(one.filters) } label: { RowLabel(Icon.saveSearch, one.name) }.modifier(SavedMenu(one: one))
            }
        } header: { if !some.isEmpty { Text(t("searches")) } }
            .listRowBackground(Look.paper)
    }
}

/// What can be done with one of them, after a long press.
private struct SavedMenu: ViewModifier {
    let one: SavedSearch
    @State private var isNaming = false
    @State private var isRemoving = false
    @State private var name = ""

    func body(content: Content) -> some View {
        content.contextMenu {
            Button(t("rename"), systemImage: Icon.rename) { (name, isNaming) = (one.name, true) }
            Button(t("remove"), systemImage: Icon.bin, role: .destructive) { isRemoving = true }
        }
        .naming(t("rename_title", one.name), isOn: $isNaming, text: $name, yes: t("rename")) {
            work { try await raff.search.change(one, name: name) }
        }
        .confirmationDialog(t("search_remove", one.name), isPresented: $isRemoving, titleVisibility: .visible) {
            Button(t("remove"), role: .destructive) { work { try await raff.search.remove(one) } }
        } message: { Text(t("search_remove_text")) }
    }
}

/// Saves the search that is open. If it was a saved one before somebody changed it, they choose what becomes of the changes.
struct SaveButton: View {
    let wanted: Wanted
    let narrow: Narrow?
    @State private var last: String?
    @State private var isNaming = false
    @State private var isAsking = false
    @State private var name = ""

    var body: some View {
        let all = raff.search.saved
        let saved = all.first { Wanted.of($0.filters) == wanted }
        let before = all.first { $0.id == last }
        Button(t("search_save"), systemImage: saved == nil ? Icon.saveSearch : "bookmark.fill") {
            if before == nil { begin() } else { isAsking = true }
        }
        .disabled(saved != nil || !wanted.isAsked)
        .onChange(of: [saved?.id, "\(wanted.isAsked)"], initial: true) { if saved != nil || !wanted.isAsked { last = saved?.id } }
        .confirmationDialog(t("search_save"), isPresented: $isAsking, titleVisibility: .visible) {
            if let before {
                Button(t("search_save_changes", before.name)) { work { try await raff.search.change(before, wanted: wanted) } }
            }
            Button(t("search_save_new"), action: begin)
        }
        .naming(t("search_save"), isOn: $isNaming, text: $name, yes: t("save")) {
            work { try await raff.search.save(name, wanted) }
        }
    }

    private func begin() {
        let words = [wanted.words] + (narrow?.active.map(\.label) ?? [])
        (name, isNaming) = (String(words.filter { !$0.isEmpty }.joined(separator: ", ").prefix(50)), true)
    }
}
