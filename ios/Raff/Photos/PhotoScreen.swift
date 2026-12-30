import Photos
import PhotosUI
import SwiftUI

/// Everything about photos that upload by themselves: whether, when, where to, and which ones.
struct PhotoScreen: View {
    @State private var isStarting = false
    @State private var isPlacing = false
    @State private var isStopping = false
    @State private var isChoosing = false
    /// What counts as soon as a folder is chosen.
    @State private var next: PhotoChoice?

    var body: some View {
        let photos = raff.photos
        let choice = photos.choice
        let going = raff.uploads.photos
        let isGoing = choice.isOn && photos.waiting > 0
        Groups {
            Section {
                Toggle(isOn: Binding { choice.isOn } set: { if $0 { begin() } else { isStopping = true } }) {
                    RowLabel(Icon.photos, t("photos_upload"))
                }
                if isGoing, photos.maySee, choice.folder != nil {
                    VStack(alignment: .leading, spacing: 8) {
                        Text([t("photos_done", photos.done), t(photos.isWaitingForWifi ? "photos_waiting_wifi" : "photos_waiting", photos.waiting)].joined(separator: ", "))
                            .font(.subheadline.monospacedDigit()).foregroundStyle(Look.mute)
                        Mosaic(done: Double(photos.done) / Double(max(1, photos.done + photos.left)))
                    }
                    .padding(.vertical, 4)
                } else if choice.isOn, photos.maySee, choice.folder != nil, photos.done > 0 {
                    Label(t("photos_all_done"), systemImage: Icon.check).font(.subheadline).foregroundStyle(Look.mute)
                }
                if choice.isOn, !photos.maySee {
                    trouble(t("photos_not_allowed"), t("allow")) {
                        // iOS asks only once. After that, only its settings can change it.
                        if photos.wasAsked { openSettings() } else { Task { if await photos.allow() { photos.look() } } }
                    }
                } else if choice.isOn, photos.seesSome {
                    SomeNote()
                }
                if choice.isOn, photos.maySee, choice.folder == nil {
                    trouble(t("photos_need_folder"), t("photos_folder")) { (next, isPlacing) = (choice, true) }
                }
                if going.failed > 0 {
                    trouble(t("upload_failed", going.failed), t("try_again")) { raff.uploads.tryAgain() }
                }
            } footer: { Text(t(choice.isOn && !isGoing ? "photos_next" : "photos_hint")) }
            if choice.isOn {
                Section {
                    Toggle(isOn: Binding { choice.onlyWifi } set: { isOn in photos.change { $0.onlyWifi = isOn } }) {
                        RowLabel("wifi", t("photos_wifi"), t("photos_wifi_hint"))
                    }
                    if let folder = choice.folder {
                        Button { (next, isPlacing) = (choice, true) } label: {
                            LabeledContent { Opens { FolderName(folder: folder) } } label: { RowLabel(Icon.files, t("photos_folder")) }
                        }
                    }
                    if photos.maySee {
                        Button { isChoosing = true } label: {
                            let some = (photos.albums ?? []).filter { choice.albums?.contains($0.id) ?? $0.isAll }
                            LabeledContent { Opens { Text(some.map(\.name).joined(separator: ", ")).lineLimit(1) } } label: { RowLabel("rectangle.stack", t("photos_albums")) }
                        }
                    }
                }
            }
        }
        .navigationTitle(t("photos")).navigationBarTitleDisplayMode(.inline)
        .task(id: photos.changes) { await photos.readAlbums() }
        .confirmationDialog(t("photos_stop_title"), isPresented: $isStopping, titleVisibility: .visible) {
            Button(t("photos_stop"), role: .destructive) { photos.change { $0.isOn = false } }
            Button(t("upload_keep"), role: .cancel) {}
        } message: { Text((photos.waiting > 0 ? t("photos_not_yet", photos.waiting) + " " : "") + t("photos_stop_text")) }
        .sheet(isPresented: $isStarting) {
            ChooseAlbums(isStart: true) { ids in
                var new = choice
                (new.isOn, new.albums) = (true, ids)
                if new.folder == nil {
                    next = new
                    Task { try? await Task.sleep(for: .milliseconds(500)); isPlacing = true }
                } else { photos.change { $0 = new } }
            }
            .sheeted()
        }
        .sheet(isPresented: $isChoosing) { ChooseAlbums(isStart: false) { ids in photos.change { $0.albums = ids } }.sheeted() }
        .sheet(isPresented: $isPlacing) {
            ChoosePlace(now: choice.folder) { place in
                var new = next ?? choice
                new.folder = place
                photos.change { $0 = new }
            }
            .sheeted()
        }
    }

    private func begin() {
        Task {
            if await raff.photos.allow() { isStarting = true } else {
                raff.notices.tell(t("photos_not_allowed"), t("allow")) { openSettings() }
            }
        }
    }

    private func trouble(_ text: String, _ way: String, _ action: @escaping () -> Void) -> some View {
        Beside {
            Label(text, systemImage: Icon.failed).foregroundStyle(Look.danger)
            Spacer()
            Button(way, action: action).buttonStyle(.bordered)
        }
    }

    /// Somebody can give it another name.
    private struct FolderName: View {
        let folder: PhotoChoice.Place
        @State private var name: String?
        var body: some View {
            Text(name ?? folder.name).lineLimit(1).task(id: folder.id) {
                for await some in raff.files.follow(these: [folder.id]) { name = some.first?.name }
            }
        }
    }
}

private func openSettings() {
    if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
}

/// Somebody chose a few of them in the question of iOS. Here they choose others, or allow all.
private struct SomeNote: View {
    @State private var isAsking = false
    var body: some View {
        Beside {
            Label(t("photos_some"), systemImage: Icon.photos).font(.subheadline).foregroundStyle(Look.mute)
            Spacer()
            Button(t("change")) { isAsking = true }.buttonStyle(.bordered)
                .confirmationDialog(t("photos_some"), isPresented: $isAsking, titleVisibility: .visible) {
                    Button(t("photos_pick")) { if let top = window?.rootViewController?.top { PHPhotoLibrary.shared().presentLimitedLibraryPicker(from: top) } }
                    Button(t("photos_all"), action: openSettings)
                }
        }
    }
}

/// Which ones, and before the first one goes also how many that are.
private struct ChooseAlbums: View {
    let isStart: Bool
    let onDone: (Set<String>?) -> Void
    /// Nothing until somebody changed something here.
    @State private var chosen: Set<String>?
    @Environment(\.dismiss) private var close

    var body: some View {
        let photos = raff.photos
        let albums = photos.albums ?? []
        let chosen = chosen ?? Set(albums.filter { photos.choice.albums?.contains($0.id) ?? $0.isAll }.map(\.id))
        let some = albums.filter { chosen.contains($0.id) }
        // Everything is in the first one already.
        let count = some.first(where: \.isAll)?.count ?? some.map(\.count).reduce(0, +)
        NavigationStack {
            Groups {
                if photos.albums == nil { RowBones(count: 4).listRowInsets(.init()) } else if photos.seesSome { SomeNote() }
                ForEach(albums) { album in
                    Button { self.chosen = chosen.symmetricDifference([album.id]) } label: {
                        HStack(spacing: 14) {
                            Cover(id: album.cover)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(album.name.isEmpty ? t("photos_no_name") : album.name).foregroundStyle(Look.ink)
                                Text(t("photos_count", album.count)).font(.footnote).foregroundStyle(Look.mute)
                            }
                            Spacer()
                            let isOn = chosen.contains(album.id)
                            Image(systemName: isOn ? "checkmark.circle.fill" : "circle").font(.title3).foregroundStyle(isOn ? Look.accent : Look.field)
                        }
                    }
                    .accessibilityAddTraits(chosen.contains(album.id) ? .isSelected : [])
                }
            }
            .navigationTitle(t(isStart ? "photos_which" : "photos_albums")).navigationBarTitleDisplayMode(.inline)
            .task(id: photos.changes) { await photos.readAlbums() }
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(t("close"), systemImage: Icon.close) { close() } } }
            .safeAreaInset(edge: .bottom) {
                VStack(alignment: .leading, spacing: 6) {
                    Text(some.isEmpty ? t("photos_choose") : t("photos_count", count)).font(.headline).opacity(photos.albums == nil ? 0 : 1)
                    if isStart { Text(t(raff.photos.choice.onlyWifi ? "photos_how_wifi" : "photos_how")).font(.footnote).foregroundStyle(Look.mute) }
                    MainButton(t(isStart ? raff.photos.choice.folder == nil ? "go_on" : "photos_start" : "save")) {
                        // With the whole library, what is not there yet counts later too.
                        onDone(some.contains(where: \.isAll) ? nil : chosen)
                        close()
                    }
                    .disabled(some.isEmpty).padding(.top, 6)
                }
                .padding(16).background(.bar)
            }
        }
    }

    private struct Cover: View {
        let id: String?
        @State private var image: UIImage?
        var body: some View {
            ZStack { if let image { Image(uiImage: image).renderingMode(.original).resizable().scaledToFill() } else { Look.line } }
                .frame(width: 44, height: 44).clipShape(.rect(cornerRadius: 6)).accessibilityHidden(true)
                .task(id: id) {
                    guard let id, let photo = PHAsset.fetchAssets(withLocalIdentifiers: [id], options: nil).firstObject else { return }
                    let how = PHImageRequestOptions()
                    how.isNetworkAccessAllowed = true
                    PHImageManager.default().requestImage(for: photo, targetSize: CGSize(width: 132, height: 132), contentMode: .aspectFill, options: how) { new, _ in
                        Task { @MainActor in if let new { image = new } }
                    }
                }
        }
    }
}

/// No folder comes from nowhere: somebody creates one with a press, or takes one of theirs.
private struct ChoosePlace: View {
    let now: PhotoChoice.Place?
    let onChosen: (PhotoChoice.Place) -> Void
    @State private var isBusy = false
    @State private var loose: PhotoChoice.Place?
    @State private var trouble: String?
    @Environment(\.dismiss) private var close

    var body: some View {
        let mine = raff.login.account?.folder ?? ""
        let usual = t("photos_usual")
        NavigationStack {
            Followed(id: mine) { listing, _ in
                Groups {
                    Section {
                        if let listing {
                            let there = listing.lines.first { $0.item.isFolder && $0.item.name == usual }
                            Button {
                                if let there { take(PhotoChoice.Place(id: there.id, name: usual)) } else { create(mine, usual) }
                            } label: {
                                RowLabel(there == nil ? Icon.newFolder : Icon.files, there == nil ? t("photos_create", usual) : usual, t(there == nil ? "photos_create_hint" : "photos_there_hint"))
                            }
                            .disabled(isBusy)
                        } else { RowBones(count: 1).listRowInsets(.init()) }
                        NavigationLink(value: Elsewhere()) { RowLabel(Icon.move, t("photos_elsewhere"), t("photos_elsewhere_hint")) }
                        if let trouble { Text(trouble).foregroundStyle(Look.danger) }
                    } footer: { if now != nil { Text(t("photos_stays")) } }
                }
            }
            .navigationTitle(t("photos_place")).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(t("close"), systemImage: Icon.close) { close() } } }
            .navigationDestination(for: Elsewhere.self) { _ in
                ChooseFolder(title: t("photos_to"), yes: t("upload_here"), closes: false) { id, name in
                    let place = PhotoChoice.Place(id: id, name: name)
                    if raff.files.drives.contains(where: { $0.folder == id }) { loose = place } else { take(place) }
                }
            }
        }
        .confirmationDialog(
            t("photos_loose_title", loose?.name ?? ""), isPresented: Binding { loose != nil } set: { if !$0 { loose = nil } },
            titleVisibility: .visible, presenting: loose
        ) { place in
            Button(t("photos_loose", place.name)) { take(place) }
            Button(t("photos_elsewhere"), role: .cancel) {}
        } message: { _ in Text(t("photos_loose_text")) }
        .presentationDetents([.medium, .large])
    }

    private struct Elsewhere: Hashable {}

    private func take(_ place: PhotoChoice.Place) { onChosen(place); close() }

    private func create(_ mine: String, _ name: String) {
        isBusy = true
        Task {
            defer { isBusy = false }
            do { take(PhotoChoice.Place(id: try await raff.files.addFolder(mine, name), name: name)) } catch { trouble = explain(error) }
        }
    }
}
