import PDFKit
import SwiftUI

/// Where a search found something in a file.
struct Mark: Hashable {
    var page: Int?
    var words: [String]
}

/// A file that is open over everything, and those beside it.
struct Viewing: Identifiable {
    let id = UUID()
    var items: [Entry]
    let first: String
    var marks: [String: Mark] = [:]
    /// They are in a zip. There is nothing to do with them but look, and send them somewhere.
    var isInside = false
}

extension Raff {
    func view(_ item: Entry, among items: [Entry], marks: [String: Mark] = [:]) {
        let files = items.filter { !$0.isFolder && !$0.isZip }
        viewing = Viewing(items: files.contains { $0.id == item.id } ? files : [item], first: item.id, marks: marks)
    }
}

/// Shows files, one page each. A finger to the side goes to the next one, and down closes it.
struct Viewer: View {
    let viewing: Viewing
    @State private var items: [Entry]
    /// Of all of them, also of those that are not known yet.
    @State private var ids: [String]
    @State private var here: String?
    @State private var editing: Entry?
    @State private var isBare = false
    /// A picture that is larger than the screen moves itself, and not the page.
    @State private var isHeld = false
    @State private var pull: CGFloat = 0
    @Environment(\.dismiss) private var close

    init(viewing: Viewing) {
        self.viewing = viewing
        _items = State(initialValue: viewing.items)
        _ids = State(initialValue: viewing.items.map(\.id))
        _here = State(initialValue: viewing.first)
    }

    var body: some View {
        let item = items.first { $0.id == here }
        let asked = raff.asked
        NavigationStack {
            GeometryReader { room in
                Pager(ids: items.map(\.id), here: $here, isHeld: isHeld) { id in
                    if let one = items.first(where: { $0.id == id }) {
                        Page(item: one, mark: viewing.marks[id], isHere: id == here, edges: room.safeAreaInsets, isBare: $isBare, isHeld: $isHeld)
                    }
                }
                .offset(y: pull).background((item?.isMedia == false ? Look.paper : Look.night).opacity(1 - min(pull / 600, 0.6))).ignoresSafeArea()
                .simultaneousGesture(DragGesture(minimumDistance: 24).onChanged { move in
                    let isDown = move.translation.height > abs(move.translation.width) * 2
                    if item?.what == .picture || item?.what == .video, !isHeld, isDown || pull > 0 { pull = max(0, move.translation.height) }
                }.onEnded { move in
                    if pull > 120 || (pull > 0 && move.predictedEndTranslation.height > 400) { close() } else { withAnimation(.snappy) { pull = 0 } }
                })
            }
            .navigationTitle(item?.name ?? "").navigationBarTitleDisplayMode(.inline)
            .toolbar(isBare ? .hidden : .visible, for: .navigationBar, .bottomBar)
            .toolbarBackground(.visible, for: .navigationBar, .bottomBar)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(t("close"), systemImage: Icon.close) { close() } }
                if let item {
                    if !viewing.isInside { ToolbarItem(placement: .primaryAction) { FileMenuButton(items: [item]) } }
                    ToolbarItemGroup(placement: .bottomBar) {
                        Button(t("send_copy"), systemImage: Icon.send) { raff.actions.send([item]) }.disabled(item.scan == .infected)
                        if !viewing.isInside {
                            Spacer()
                            Button(t(item.isStarred ? "unstar" : "star"), systemImage: item.isStarred ? "star.fill" : Icon.star) {
                                raff.actions.star([item], !item.isStarred)
                            }
                            Spacer()
                            if item.isEditable {
                                Button(t("edit_picture"), systemImage: Icon.edit) { editing = item }
                                Spacer()
                            }
                            Button(t("remove_file"), systemImage: Icon.bin) { remove(item) }.disabled(!item.level.may(.edit))
                        }
                    }
                }
            }
        }
        .statusBarHidden(isBare).noticed().tint(Look.accent)
        // Pictures, films and music lie on black, so everything around them is dark too.
        .preferredColorScheme(item?.isMedia == true ? .dark : raff.choices.now.theme.scheme)
        .task(id: ids) {
            if viewing.isInside { return }
            for await new in raff.files.follow(these: ids) where !new.isEmpty { items = new }
        }
        .task(id: here) {
            isHeld = false
            // Only a picture or a film brings the bars back when somebody touches it.
            if ![.picture, .video].contains(items.first { $0.id == here }?.what) { isBare = false }
            if let here, !viewing.isInside { raff.files.wasOpened(here) }
        }
        .sheet(item: Binding { asked } set: { raff.asked = $0 }) { AskedSheet(asked: $0).sheeted() }
        .fullScreenCover(item: $editing) { old in
            EditPhoto(item: old) { became in
                editing = nil
                if became != old.id { show(became, after: old.id) }
            }
        }
    }

    /// It could only be saved beside the old one, so that is the next one now.
    private func show(_ new: String, after old: String) {
        Task {
            guard let item = await raff.files.these([new]).first, let index = items.firstIndex(where: { $0.id == old }) else { return }
            items.insert(item, at: index + 1)
            ids = items.map(\.id)
            here = new
        }
    }

    private func remove(_ item: Entry) {
        let index = items.firstIndex(of: item) ?? 0
        let next = items.count > 1 ? items[index + 1 < items.count ? index + 1 : index - 1].id : nil
        raff.actions.remove([item])
        if let next { withAnimation { here = next } } else { close() }
    }
}

private extension Entry {
    var isMedia: Bool { [.picture, .video, .sound].contains(what) }
}

/// One file, in the way that suits it best.
private struct Page: View {
    let item: Entry
    let mark: Mark?
    let isHere: Bool
    /// Pictures go below the bars, and everything else ends there.
    let edges: EdgeInsets
    @Binding var isBare: Bool
    @Binding var isHeld: Bool
    @State private var isTrusted = false

    var body: some View {
        Group {
            if item.scan == .infected {
                Nothing(t("state_virus"), t("virus_text"))
            } else if item.scan == .not_scannable, !isTrusted, item.changedBy != raff.login.account?.name {
                Nothing(title: t("not_checked_warning"), text: nil) {
                    Button(t("open")) { isTrusted = true }.buttonStyle(.bordered)
                }
            } else {
                switch item.what {
                case .picture where item.isDrawn || item.hasLarge || item.hasSmall:
                    PhotoPage(item: item, isBare: $isBare, isHeld: $isHeld).ignoresSafeArea()
                case .video, .sound: FilmPage(item: item, isHere: isHere, edges: edges, isBare: $isBare).ignoresSafeArea()
                case .text: Loaded(item: item) { TextPage(item: item, file: $0, mark: mark) }
                case .sheet where !OtherPage.papers.contains(endingOf(item.name)): TablePage(item: item, mark: mark)
                case .pdf: Loaded(item: item) { file in PdfPage(mark: mark) { PDFDocument(url: file) } }
                case .doc where MadePage.papers.contains(endingOf(item.name)): MadePage(item: item, mark: mark)
                default: Loaded(item: item) { OtherPage(item: item, file: $0) }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(item.isMedia ? .init() : edges)
        .background(item.isMedia ? .clear : Look.paper)
        .environment(\.colorScheme, item.isMedia ? .dark : raff.scheme)
    }
}

extension Raff {
    var scheme: ColorScheme {
        choices.now.theme.scheme ?? (UITraitCollection.current.userInterfaceStyle == .dark ? .dark : .light)
    }
}

/// Brings the whole file here first, and shows how much of it is there. Until then there is its picture.
struct Loaded<Content: View>: View {
    let item: Entry
    @ViewBuilder let content: (URL) -> Content
    @State private var file: URL?
    @State private var part = 0.0
    @State private var trouble: (any Error)?
    @State private var tries = 0

    var body: some View {
        Group {
            if let file = file ?? raff.copies.have(item) {
                content(file)
            } else if let trouble {
                TroubleNote(error: trouble) { tries += 1 }
            } else {
                Loading(item: item, part: part)
            }
        }
        .task(id: "\(item.version ?? "") \(tries)") {
            trouble = nil
            do { file = try await raff.copies.get(item) { part = $0 } } catch { if !isCancelled(error) { trouble = error } }
        }
    }
}

struct Loading: View {
    let item: Entry
    /// So much of it is here. Nothing if the server has to make it first.
    let part: Double?
    @State private var isSlow = false
    var body: some View {
        VStack(spacing: 20) {
            if let request = picture(of: item, isLarge: item.hasLarge) {
                Still(request: request).frame(maxWidth: 300, maxHeight: 380).modifier(Breathing())
            } else {
                FileIcon(item, size: 72)
            }
            if let part {
                Mosaic(done: part).frame(width: 220)
                Text(t("upload_size", Words.size(Int(Double(item.bytes) * part)), Words.size(item.bytes)))
                    .font(.footnote.monospacedDigit()).foregroundStyle(Look.mute)
            } else if isSlow {
                Text(t("pages_slow")).font(.footnote).foregroundStyle(Look.mute).multilineTextAlignment(.center)
            }
        }
        .task { isSlow = (try? await Task.sleep(for: .seconds(3))) != nil }
    }
}
