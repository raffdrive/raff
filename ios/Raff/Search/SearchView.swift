import SwiftUI

/// A search that is a place of its own: a saved one, similar files, or the days around a photo.
struct SearchScreen: View {
    @State private var wanted: Wanted
    @State private var isSearching: Bool

    init(first: Wanted) {
        _wanted = State(initialValue: first)
        _isSearching = State(initialValue: !first.isAsked)
    }

    var body: some View {
        SearchView(wanted: $wanted).background(Look.paper)
            .modifier(SearchField(isOn: $isSearching, text: $wanted.text, title: nil, prompt: t("search")))
            .navigationTitle(t("search"))
    }
}

/// A list with a search above it. It stays below the search, so whoever comes back is where they were.
struct Searching: ViewModifier {
    @Binding var isOn: Bool
    @Binding var wanted: Wanted
    /// Of a main place. It is a large one.
    let title: String?
    let prompt: String
    @State private var first: Wanted?

    func body(content: Content) -> some View {
        content.opacity(isOn ? 0 : 1).accessibilityHidden(isOn).allowsHitTesting(!isOn)
            .overlay { if isOn { SearchView(wanted: $wanted) } }
            .modifier(SearchField(isOn: $isOn, text: $wanted.text, title: title, prompt: prompt, canEnd: true))
            // The next search begins from the beginning.
            .onChange(of: isOn, initial: true) { if first == nil { first = wanted } else if !isOn, let first { wanted = first } }
    }
}

/// The field of iOS on an iPhone. On an iPad that one has no button to end the search, and it ends by itself with the
/// keyboard, so there it is our own: it stands beside the title and stays there, and only what is below it changes.
struct SearchField: ViewModifier {
    @Binding var isOn: Bool
    @Binding var text: String
    let title: String?
    let prompt: String
    var canEnd = false

    func body(content: Content) -> some View {
        if isPad {
            content.safeAreaInset(edge: .top, spacing: 0) { Row(isOn: $isOn, text: $text, title: title, prompt: prompt, canEnd: canEnd) }
                .navigationBarTitleDisplayMode(.inline).modifier(NoTitle(isOn: title != nil))
        } else {
            // Only below a large title it hides itself while somebody scrolls. In a folder it would lie on top of the first
            // file while the page slides in.
            content.searchable(text: $text, isPresented: $isOn, placement: .navigationBarDrawer(displayMode: title == nil ? .always : .automatic), prompt: prompt)
                .navigationBarTitleDisplayMode(title == nil ? .inline : .large)
        }
    }

    /// The row says it already.
    private struct NoTitle: ViewModifier {
        let isOn: Bool
        func body(content: Content) -> some View {
            if #available(iOS 18, *) { content.toolbar(removing: isOn ? .title : nil) } else {
                content.toolbar { if isOn { ToolbarItem(placement: .principal) { Color.clear.accessibilityHidden(true) } } }
            }
        }
    }

    private struct Row: View {
        @Binding var isOn: Bool
        @Binding var text: String
        let title: String?
        let prompt: String
        let canEnd: Bool
        @FocusState private var isTyping: Bool

        var body: some View {
            HStack(spacing: 0) {
                if let title { Text(title).font(.title.bold()).foregroundStyle(Look.ink).lineLimit(1).fixedSize().padding(.trailing, 20).accessibilityAddTraits(.isHeader) }
                HStack(spacing: 10) {
                    Image(systemName: Icon.search).foregroundStyle(Look.mute).accessibilityHidden(true)
                    TextField(prompt, text: $text, prompt: Text(prompt).foregroundStyle(Look.mute)).focused($isTyping)
                        .submitLabel(.search).autocorrectionDisabled().textInputAutocapitalization(.never).frame(minHeight: 44)
                    if !text.isEmpty {
                        Button { (text, isTyping) = ("", true) } label: {
                            Image(systemName: "xmark.circle.fill").foregroundStyle(Look.mute).frame(width: 44, height: 44).contentShape(.rect)
                        }
                        .buttonStyle(.plain).accessibilityLabel(t("search_clear"))
                    }
                }
                .padding(.leading, 14).background(Look.panel, in: .capsule).contentShape(.capsule).onTapGesture { isTyping = true }
                if canEnd, isOn {
                    // In the same moment, iOS would move the whole page along with the keyboard.
                    Button(t("cancel")) { isOn = false; Task { isTyping = false } }.keyboardShortcut(.cancelAction)
                        .foregroundStyle(Look.accent).padding(.leading, 16).frame(minHeight: 44)
                        .transition(.move(edge: .trailing).combined(with: .opacity))
                }
            }
            .animation(.snappy(duration: 0.25), value: isOn)
            .padding(.horizontal, 16).padding(.vertical, 6)
            // Nothing shines through between the field and the title.
            .background(Look.paper, ignoresSafeAreaEdges: .top)
            .onChange(of: isTyping) { if isTyping { isOn = true } }
            .onAppear { if isOn, text.isEmpty { isTyping = true } }
        }
    }
}

/// Finds while somebody types.
struct SearchView: View {
    @Binding var wanted: Wanted
    @State private var finding: Finding
    @State private var about: AboutSearch?
    /// Counts how often somebody wanted to try it again.
    @State private var tries = 0
    /// The files as they are now: somebody may do something with what they found.
    @State private var live: [String: Entry]?
    @State private var watched: [String] = []

    init(wanted: Binding<Wanted>) {
        _wanted = wanted
        _finding = State(initialValue: Finding(wanted.wrappedValue))
    }

    /// Many folders with this name would hide the files below them.
    private static let few = 5

    var body: some View {
        let hits = finding.hits.map(current)
        let names = hits?.names ?? []
        let known = Set(names.map(\.id))
        let inside = (hits?.inside ?? []).filter { !known.contains($0.id) }
        let shown = known.union(inside.map(\.id))
        // They come last, so nothing moves them down.
        let similar = hits?.hasNames == true && hits?.hasInside == true ? (hits?.similar ?? []).filter { !shown.contains($0.id) } : []
        let all = names + (inside + similar).map(\.line)
        ScrollViewReader { scroll in
            List {
                Section {
                    FilterBar(wanted: $wanted, about: about, isSaid: hits?.trouble != nil) { tries += 1 }.id("top")
                    if hits != nil {
                        // Not in the bar at the top: on an iPhone that one is gone while somebody searches.
                        HStack(spacing: 0) {
                            CountLine(wanted: $wanted, about: hits?.isWhole == true && hits?.isEmpty == true ? nil : about, hasSimilar: !similar.isEmpty)
                            SaveButton(wanted: wanted, narrow: about?.wanted == wanted ? about?.narrow : nil)
                        }
                    }
                }
                .listRowInsets(.init()).listRowSeparator(.hidden).listRowBackground(Look.paper)
                if let hits {
                    let folders = names.filter(\.item.isFolder)
                    let hasMany = folders.count > Self.few + 1 && wanted.filters[.type] != "folder"
                    part(t("folders"), (hasMany ? Array(folders.prefix(Self.few)) : folders).map { ($0, nil) }, all, hits) {
                        if hasMany { more(t("all_folders")) { wanted.filters[.type] = "folder" } }
                    }
                    let isLast = inside.isEmpty && similar.isEmpty && hits.isWhole
                    part(t("files"), names.filter { !$0.item.isFolder }.map { ($0, nil) }, all, hits) {
                        // With trouble there is a button below that tries it again.
                        if hits.hasMore, !(isLast && hits.trouble != nil) {
                            if isLast {
                                bones(2).task(id: hits.pages) { if hits.pages > 0 { await finding.more(wanted) } }
                            } else {
                                more(t("more_files")) { Task { await finding.more(wanted) } }
                            }
                        }
                    }
                    part(t("inside_files"), inside.map { ($0.line, $0.text) }, all, hits) {}
                    part(t("similar"), similar.map { ($0.line, $0.text) }, all, hits) {}
                    Section {
                        if !hits.isWhole {
                            bones(hits.isEmpty ? 8 : 2)
                        } else if hits.isEmpty {
                            NothingFound(wanted: $wanted, hits: hits, about: about?.wanted == finding.wanted ? about : nil) { tries += 1 }
                        }
                        // Why nothing was found stands in the middle already. Without a network, one line at the bottom says it.
                        if hits.isWhole, !(hits.isEmpty && hits.trouble != nil), !(raff.files.isOffline && !hits.isEmpty) { Note(hits: hits) { tries += 1 } }
                    }
                    .listRowInsets(.init()).listRowSeparator(.hidden).listRowBackground(Look.paper)
                } else if !wanted.isAsked {
                    SavedList(wanted: $wanted)
                }
            }
            .listStyle(.plain).scrollContentBackground(.hidden).background(Look.paper).environment(\.defaultMinListRowHeight, 1).scrollDismissesKeyboard(.immediately)
            // Something else, another list. It begins at its top again.
            .onChange(of: finding.wanted) { scroll.scrollTo("top", anchor: .top) }
        }
        .task { try? await raff.search.load() }
        .onChange(of: raff.files.isOffline) {
            let missed = about?.trouble != nil || finding.hits?.trouble != nil || finding.hits?.insideTrouble == true
            if !raff.files.isOffline, missed { tries += 1 }
        }
        .task(id: Turn(wanted: wanted, tries: tries)) { await finding.find(wanted) }
        .task(id: Turn(wanted: wanted, tries: tries)) {
            if about?.trouble != nil { about = nil }
            if about != nil { try? await Task.sleep(for: .milliseconds(150)) }
            if Task.isCancelled { return }
            let new = await raff.search.about(wanted)
            if !Task.isCancelled { about = new }
        }
        .task(id: finding.hits.map(ids)) {
            guard let hits = finding.hits, !hits.isEmpty else { return }
            let ids = ids(hits)
            for await some in raff.files.follow(these: ids) {
                (live, watched) = (Dictionary(some.map { ($0.id, $0) }) { $1 }, ids)
            }
        }
    }

    private struct Turn: Hashable { var wanted: Wanted, tries: Int }

    private func ids(_ hits: Hits) -> [String] {
        var seen: Set<String> = []
        return (hits.names.map(\.id) + hits.inside.map(\.id) + hits.similar.map(\.id)).filter { seen.insert($0).inserted }
    }

    private func current(_ hits: Hits) -> Hits {
        guard let live else { return hits }
        let known = Set(watched)
        func now(_ line: Line) -> Line? {
            // What only came now is not watched yet. What was watched and is not there is gone.
            guard known.contains(line.id) else { return line }
            return live[line.id].map { Line(item: $0, listed: line.listed) }
        }
        func these(_ old: [Inner]) -> [Inner] { old.compactMap { hit in now(hit.line).map { Inner(line: $0, text: hit.text, page: hit.page) } } }
        var new = hits
        (new.names, new.inside, new.similar) = (hits.names.compactMap(now), these(hits.inside), these(hits.similar))
        return new
    }

    @ViewBuilder private func part(
        _ name: String, _ lines: [(line: Line, text: [String]?)], _ all: [Line], _ hits: Hits, @ViewBuilder end: () -> some View
    ) -> some View {
        if !lines.isEmpty {
            Section {
                ForEach(lines, id: \.line.id) { line, text in
                    FileRow(line: line, list: .links, around: text) { press(line, all, hits) }
                        .contextMenu { FileMenu(items: [line.item]) }
                        .listRowInsets(.init(top: 9, leading: 16, bottom: 9, trailing: 6))
                        .listRowSeparatorTint(Look.line).alignmentGuide(.listRowSeparatorLeading) { _ in 72 }
                }
                end().listRowSeparator(.hidden)
            } header: { Text(name) }
                .listRowBackground(Look.paper)
        }
    }

    private func more(_ name: String, _ action: @escaping () -> Void) -> some View {
        Button(name, action: action).foregroundStyle(Look.accent)
    }

    private func bones(_ count: Int) -> some View { RowBones(count: count).listRowInsets(.init()) }

    private func press(_ line: Line, _ all: [Line], _ hits: Hits) {
        let item = line.item
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        if item.isFolder {
            raff.open(.folder(id: item.id, name: item.name))
        } else if item.isZip, item.scan != .infected {
            raff.files.wasOpened(item.id)
            raff.open(.zip(id: item.id, name: item.name, folder: ""))
        } else {
            let marks = (hits.similar + hits.inside).compactMap { hit in hit.mark.map { (hit.id, $0) } }
            raff.view(item, among: all.map(\.item), marks: Dictionary(marks) { $1 })
        }
    }
}

/// So many, or at least so many.
func countOf(_ count: Int, _ isMore: Bool) -> String { Words.number(count) + (isMore ? "+" : "") }

extension Wanted {
    /// Some of the words become filters.
    mutating func take(_ offer: Offer) {
        for it in offer.filters {
            raff.search.names[it.value] = it.label
            filters[it.filter] = it.value
        }
        text = offer.text
    }
}

/// One line that is always there, so what comes late moves nothing.
private struct CountLine: View {
    @Binding var wanted: Wanted
    let about: AboutSearch?
    let hasSimilar: Bool

    var body: some View {
        // Before the first letter it counted everything there is. That says nothing about this search.
        let about = about?.wanted.isAsked == true ? about : nil
        let isOld = about.map { $0.wanted != wanted } ?? false
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                if let about, let narrow = about.narrow {
                    if narrow.count > 0 {
                        Text(t("found_count", countOf(narrow.count, narrow.isMore)))
                    } else if hasSimilar {
                        Text(t("found_no_words"))
                    }
                    // So much more is found without this folder.
                    let all = narrow.active.first { $0.filter == .in }?.without ?? 0
                    if !wanted.words.isEmpty, !about.offers.isEmpty {
                        ForEach(about.offers, id: \.self) { offer in
                            Button { if !isOld { wanted.take(offer) } } label: {
                                HStack(spacing: 8) {
                                    Text(offer.filters.map(\.label).joined(separator: " + ")).fontWeight(.semibold).foregroundStyle(Look.softInk)
                                    Text(countOf(offer.count, offer.isMore))
                                }
                                .padding(.horizontal, 14).frame(minHeight: 44).background { Capsule().fill(Look.soft).padding(.vertical, 4) }.contentShape(.rect)
                            }
                            .accessibilityHint(t("offers"))
                        }
                    } else if !isOld, narrow.count > 0, all > narrow.count {
                        Button(t("found_elsewhere", countOf(all - narrow.count, narrow.isMore))) { wanted.filters[.in] = nil }.foregroundStyle(Look.accent)
                    }
                }
            }
            .buttonStyle(.plain).lineLimit(1).font(.subheadline).foregroundStyle(Look.mute).padding(.horizontal, 16)
        }
        .scrollIndicators(.hidden).frame(minHeight: 44).opacity(isOld ? 0.5 : 1)
        .animation(.linear(duration: 0.15).delay(isOld ? 0.15 : 0), value: isOld)
    }
}

/// Never a dead end: what is there without one of the filters.
private struct NothingFound: View {
    @Binding var wanted: Wanted
    let hits: Hits
    let about: AboutSearch?
    let again: () -> Void

    var body: some View {
        if let trouble = hits.trouble {
            if isGone(trouble) { Nothing(t("file_gone")) } else { TroubleNote(error: trouble, again: again) }
        } else {
            let text = wanted.words
            let narrow = about?.narrow
            let ways = (narrow?.active ?? []).filter { $0.without > 0 && (!text.isEmpty || wanted.filters.count > 1) }
            let isShort = Finding.isShort(text)
            Nothing(title: title(text, isShort, hasWays: !ways.isEmpty)) {
                VStack(spacing: 10) {
                    if text.contains(/["“”„«][^"“”„«»]+["“”»]/) {
                        Button(t("search_no_quotes")) {
                            wanted.text = text.replacing(/["“”„«»\s]+/, with: " ").trimmingCharacters(in: .whitespaces)
                        }
                    }
                    ForEach(about?.offers ?? [], id: \.self) { offer in
                        Button(t("search_only", offer.filters.map(\.label).joined(separator: ", "), countOf(offer.count, offer.isMore))) { wanted.take(offer) }
                    }
                    ForEach(ways, id: \.self) { way in
                        Button(t("search_without", way.label, countOf(way.without, narrow?.isMore == true))) { wanted.filters[way.filter] = nil }
                    }
                }
                .buttonStyle(.bordered)
            }
        }
    }

    private func title(_ text: String, _ isShort: Bool, hasWays: Bool) -> String {
        // Our own quotes stand around it already.
        let shown = text.wholeMatch(of: /["“”„«]([^"“”„«»]+)["“”»]/).map { String($0.1) } ?? text
        if wanted.filters[.like] != nil, !hasWays { return t("similar_none") }
        if text.isEmpty || hasWays { return t("search_none_filters") }
        return t(isShort ? "search_none_short" : hits.insideTrouble ? "search_none_name" : "search_none", shown)
    }
}

/// The file that the others should be similar to is not there.
func isGone(_ error: any Error) -> Bool { [403, 404].contains(statusOf(error)) }

/// Why something may be missing.
private struct Note: View {
    let hits: Hits
    let again: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if hits.trouble != nil || hits.insideTrouble {
                Text(hits.trouble.map(explain) ?? t("inside_trouble")).foregroundStyle(Look.danger)
                Button(t("try_again"), action: again).buttonStyle(.bordered)
            } else if hits.unread > 0, hits.isEmpty {
                // It only matters to whoever did not find it.
                Text(t("inside_unread", hits.unread))
            } else if hits.hasMoreInside {
                Text(t("inside_more"))
            }
        }
        .font(.subheadline).foregroundStyle(Look.mute).padding(16)
    }
}
