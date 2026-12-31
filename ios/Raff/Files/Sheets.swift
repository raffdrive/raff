import MapKit
import SwiftUI

/// The words that somebody gave to files.
struct TagSheet: View {
    let items: [Entry]
    @State private var typed = ""

    var body: some View {
        let text = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        let all = raff.files.tags ?? []
        Groups {
            Section {
                if !text.isEmpty, !all.contains(where: { $0.name.localizedCaseInsensitiveCompare(text) == .orderedSame }) {
                    Button(t("tag_add", text), systemImage: Icon.add) { add(text) }
                }
                ForEach(all.filter { text.isEmpty || $0.name.localizedStandardContains(text) }, id: \.id) { tag in
                    let isOn = items.allSatisfy { $0.tagIds.contains(tag.id) }
                    Button { raff.actions.tag(items, tag.id, isOn: !isOn) } label: {
                        HStack {
                            RowLabel(Icon.tag, tag.name)
                            Spacer()
                            if isOn { Image(systemName: Icon.check).foregroundStyle(Look.accent) }
                        }
                    }
                    .accessibilityAddTraits(isOn ? .isSelected : [])
                }
            } footer: { Text(t("tags_text")) }
        }
        .searchable(text: $typed, placement: .navigationBarDrawer(displayMode: .always), prompt: t("tag_find"))
        .onSubmit(of: .search) { if !text.isEmpty { add(text) } }
        .navigationTitle(t("tags")).task { try? await raff.files.loadTags() }
    }

    private func add(_ name: String) {
        typed = ""
        Task {
            do { raff.actions.tag(items, try await raff.files.addTag(name), isOn: true) } catch { raff.notices.tell(explain(error)) }
        }
    }
}

/// All tags, each a list of its own.
struct TagsScreen: View {
    @State private var changing: Tag?
    @State private var isNaming = false
    @State private var isRemoving = false
    @State private var name = ""
    @State private var trouble: (any Error)?

    var body: some View {
        Groups {
            if raff.files.tags == nil {
                if let trouble { TroubleNote(error: trouble, again: load).listRowBackground(Color.clear) } else { RowBones(count: 4).listRowInsets(.init()) }
            }
            ForEach(raff.files.tags ?? [], id: \.id) { tag in
                NavigationLink(value: Place.tag(id: tag.id, name: tag.name)) { RowLabel(Icon.tag, tag.name) }
                    .swipeActions {
                        Button(t("remove"), systemImage: Icon.bin) { (changing, isRemoving) = (tag, true) }.tint(Look.dangerFill)
                        Button(t("rename"), systemImage: Icon.rename) { (changing, name, isNaming) = (tag, tag.name, true) }.tint(Look.button)
                    }
            }
        }
        .overlay { if raff.files.tags?.isEmpty == true { Nothing(t("empty_tags"), t("empty_tags_text")) } }
        .navigationTitle(t("tags")).navigationBarTitleDisplayMode(.inline)
        .task { await load() }
        .naming(t("rename_title", changing?.name ?? ""), isOn: $isNaming, text: $name, yes: t("rename")) {
            if let changing { work { try await raff.files.renameTag(changing.id, name) } }
        }
        .confirmationDialog(t("tag_remove_title", changing?.name ?? ""), isPresented: $isRemoving, titleVisibility: .visible) {
            Button(t("tag_remove"), role: .destructive) { if let changing { work { try await raff.files.removeTag(changing.id) } } }
        } message: { Text(t("tag_remove_text")) }
    }

    private func load() async {
        trouble = nil
        do { try await raff.files.loadTags() } catch { if !isCancelled(error) { trouble = error } }
    }
}

/// Does it, and a line says why if it does not work.
func work(_ work: @escaping () async throws -> Void) {
    Task { do { try await work() } catch { if !isCancelled(error) { raff.notices.tell(explain(error)) } } }
}

/// What was in this file before. Any of it can come back, as the newest one.
struct VersionSheet: View {
    let item: Entry
    @State private var restoring: String?

    var body: some View {
        let answer = raff.answers.versions(item.id)
        Groups {
            if let versions = answer.now {
                ForEach(versions, id: \.id) { one in
                    let day = date(one.createdAt).formatted(date: .abbreviated, time: .shortened)
                    Beside {
                        RowLabel(Icon.versions, one.isNewest ? t("version_now") : day, Words.line([one.isNewest ? day : nil, one.createdBy, Words.size(one.bytes)]))
                        Spacer()
                        if !one.isNewest, item.level.may(.edit) {
                            Button { restore(one) } label: { Text(t("restore")).frame(minHeight: 44).contentShape(.rect) }
                                .buttonStyle(.borderless).disabled(restoring != nil).accessibilityLabel("\(t("restore")), \(day)")
                        }
                    }
                }
            } else if let trouble = answer.trouble {
                TroubleNote(error: trouble) { await answer.load() }
            } else { RowBones(count: 2).listRowInsets(.init()) }
        }
        .navigationTitle(t("versions_of", item.name)).task(id: item.version) { await answer.load() }
    }

    private func restore(_ one: Version) {
        restoring = one.id
        work {
            defer { restoring = nil }
            try await raff.login.api.tell("POST", "files/\(item.id)/versions/\(one.id)/restore")
            try? await raff.files.askNow()
            await raff.answers.versions(item.id).load()
        }
    }
}

/// Everything that Raff knows about a file, and what happened to it.
struct DetailSheet: View {
    let item: Entry
    /// The name of the folder it is in.
    @State private var home: String?
    @State private var showsActivity = false
    @Environment(\.dismiss) private var close

    var body: some View {
        Groups {
            Section {
                Picker(t("details"), selection: $showsActivity) {
                    Text(t("details")).tag(false)
                    Text(t("activity")).tag(true)
                }
                .pickerStyle(.segmented).listRowBackground(Color.clear).listRowInsets(.init())
            }
            if showsActivity { ActivityPart(item: item) } else { facts }
        }
        .navigationTitle(item.name)
        // Whoever got only this file from somebody else cannot see where it is.
        .task(id: item.folder) { if let folder = item.folder { home = await raff.files.nameOf(folder) } else { home = t("shared") } }
        .task { if item.level.may(.manage) { await raff.answers.access(item.id).load() } }
        .task(id: item.version) { if !item.isFolder { await raff.answers.versions(item.id).load() } }
        .task(id: item.version) { if item.what == .picture { await raff.answers.photo(item.id, item.version).load() } }
        .task(id: showsActivity) { if showsActivity { await raff.answers.activity(item.id).load() } }
    }

    @ViewBuilder private var facts: some View {
        if let request = picture(of: item, isLarge: item.hasLarge) {
            Section { Still(request: request).frame(height: 190).frame(maxWidth: .infinity) }.listRowBackground(Color.clear)
        }
        Section {
            let day = Words.long(item.changedAt)
            LabeledContent(t("changed"), value: item.changedBy.map { t("when_by", day, $0) } ?? day)
            if !item.isFolder { LabeledContent(t("size"), value: Words.size(item.bytes)) }
            if let home {
                LabeledContent(t("place")) {
                    Button(home) { if let folder = item.folder { go(.folder(id: folder, name: home)) } else { go(.list(.shared)) } }
                }
            } else { fact("place", nil) }
            LabeledContent(t("tags"), value: raff.files.names(of: item).nonEmpty?.joined(separator: ", ") ?? "–")
            if item.level.may(.manage) {
                let answer = raff.answers.access(item.id)
                let names = answer.now?.map { $0.isLink ? t("anyone_with_link") : $0.person == raff.login.account?.id ? t("you") : $0.name }
                fact("seen_by", names?.formatted(.list(type: .and)) ?? answer.trouble.map { _ in "–" })
            }
            if !item.isFolder, let (icon, text, ink) = check {
                LabeledContent(t("virus_check")) { Text("\(Image(systemName: icon)) \(text)").foregroundStyle(ink) }
            }
            // Below what is there from the start, because it comes a moment later.
            if !item.isFolder, let count = raff.answers.versions(item.id).now?.count, count > 1 {
                LabeledContent(t("versions"), value: t("versions_count", count))
            }
        }
        if item.what == .picture { PhotoPart(item: item) }
    }

    /// What the server still has to say is a bone until then.
    @ViewBuilder private func fact(_ name: String, _ value: String?) -> some View {
        if let value { LabeledContent(t(name), value: value) } else { LabeledContent(t(name)) { Bones { Bone(width: 96) } } }
    }

    private var check: (icon: String, text: String, ink: Color)? {
        switch item.scan {
        case .clean: (Icon.clean, t("check_clean"), Look.second)
        case .infected: (Icon.virus, t("check_virus"), Look.danger)
        case .not_scannable: (Icon.notChecked, t("check_impossible"), Look.mute)
        default: raff.login.account?.scansFiles == true ? (Icon.unchecked, t("check_waiting"), Look.mute) : nil
        }
    }

    private func go(_ place: Place) { close(); raff.open(place) }

    /// What the camera wrote into a photo.
    private struct PhotoPart: View {
        let item: Entry
        var body: some View {
            let answer = raff.answers.photo(item.id, item.version)
            Section {
                if let about = answer.now {
                    if let taken = about.takenAt { LabeledContent(t("photo_taken"), value: Words.long(date(taken))) }
                    if let camera = about.camera { LabeledContent(t("photo_camera"), value: camera) }
                    if let width = about.width, let height = about.height { LabeledContent(t("photo_size"), value: "\(width) × \(height)") }
                    if let place = about.place {
                        if let town = place.town { LabeledContent(t("photo_place"), value: town.kilometres < 3 ? town.name : t("photo_near", town.name)) }
                        let at = CLLocationCoordinate2D(latitude: place.latitude, longitude: place.longitude)
                        Button { MKMapItem(placemark: MKPlacemark(coordinate: at)).openInMaps() } label: {
                            Map(initialPosition: .region(MKCoordinateRegion(center: at, latitudinalMeters: 4000, longitudinalMeters: 4000)), interactionModes: []) { Marker("", coordinate: at) }
                                .frame(height: 160).allowsHitTesting(false)
                        }
                        .buttonStyle(.plain).listRowInsets(.init()).accessibilityLabel(t("photo_place"))
                    }
                }
            }
        }
    }
}

/// What happened to a file, or to a folder and everything in it. The newest first.
private struct ActivityPart: View {
    let item: Entry
    @State private var older: [Activity] = []

    var body: some View {
        let answer = raff.answers.activity(item.id)
        Section {
            if let first = answer.now {
                let all = ([first] + older).flatMap(\.done)
                if all.isEmpty { Text(t("did_nothing")).foregroundStyle(Look.mute) }
                ForEach(Array(all.enumerated()), id: \.offset) { _, one in row(one) }
                if let next = (older.last ?? first).next {
                    Button(t("show_more")) { work { older.append(try await raff.answers.activityAfter(item.id, next)) } }
                }
            } else if let trouble = answer.trouble {
                TroubleNote(error: trouble) { await answer.load() }
            } else { RowBones(count: 3).listRowInsets(.init()) }
        }
    }

    private func row(_ one: Done) -> some View {
        let (icon, text) = said(one)
        let isSaid = one.did == .renamed || (one.count == 1 && one.items.first?.id == item.id)
        return Label {
            VStack(alignment: .leading, spacing: 2) {
                Text(text + (one.count == 1 && one.times > 1 ? " · \(t("times", one.times))" : "")).foregroundStyle(Look.ink)
                if !isSaid {
                    let more = one.count - one.items.count
                    Text((one.items.map(\.name) + (more > 0 ? [t("count_more", more)] : [])).formatted(.list(type: .and))).font(.subheadline).lineLimit(3)
                }
                let who = one.person ?? (one.did == .linkOpened ? t("did_visitor") : nil)
                Text(Words.line([who, Words.short(date(one.at))])).font(.footnote).foregroundStyle(Look.mute)
            }
        } icon: { Image(systemName: icon).foregroundStyle(Look.mute) }
    }

    private func name(_ it: Above) -> String {
        if !it.name.isEmpty { return it.name }
        return raff.files.drives.first { $0.folder == it.id && !$0.isMine }?.name ?? t("my_files")
    }

    /// The same words as on the website.
    private func said(_ one: Done) -> (String, String) {
        switch one.did {
        case .folderAdded: (Icon.newFolder, t("did_create"))
        case .fileAdded: (Icon.upload, t("did_add"))
        case .fileSaved: (Icon.versions, t("did_save"))
        case .moved: (Icon.move, one.to.map { t("did_move_to", name($0)) } ?? one.from.map { t("did_move_from", name($0)) } ?? t("did_move"))
        case .copied: (Icon.copy, t("did_copy"))
        case .renamed:
            (Icon.rename, one.newName.map { new in one.oldName.map { t("did_rename_from", $0, new) } ?? t("did_rename_to", new) } ?? t("did_rename"))
        case .trashed: (Icon.bin, t("did_trash"))
        case .restored: (Icon.restore, t("did_restore"))
        case .versionRestored: (Icon.restore, t("did_restore_version"))
        case .deleted: (Icon.bin, t("did_delete"))
        case .trashEmptied: (Icon.bin, t("did_empty"))
        case .virusFound: (Icon.virus, t("state_virus"))
        case .accessGiven: (Icon.shared, Words.line([one.whom.map { t("did_share", $0) } ?? t("did_share_somebody"), one.level?.name]))
        case .accessTaken: (Icon.shared, one.whom.map { t("did_unshare", $0) } ?? t("did_unshare_somebody"))
        case .linkMade: (Icon.link, t("did_link"))
        case .linkChanged: (Icon.link, t("did_link_change"))
        case .linkRemoved: (Icon.link, t("did_link_remove"))
        case .linkOpened: (Icon.look, t("did_link_open"))
        case .unknown: (Icon.about, "")
        }
    }
}
