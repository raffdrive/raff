import SwiftUI

extension News {
    /// The same words as on the website.
    var title: String {
        let name = name ?? ""
        return switch kind {
        case .shared: t("news_shared", by ?? t("news_somebody"), name)
        case .newDevice: t("news_device", name)
        case .virus: t("news_virus", name)
        case .diskLow: t("news_disk_low")
        case .diskFull: t("news_disk_full")
        case .damaged: t("news_damaged", count ?? 1)
        case .scannerGone: t("news_scanner")
        case .unknown: name
        }
    }

    /// What it means, and what somebody can do.
    var text: String? {
        switch kind {
        case .shared, .unknown: nil
        case .newDevice: t("news_device_text")
        case .virus: t(item == nil ? "news_virus_other" : "news_virus_text")
        case .diskLow: t("news_disk_low_text")
        case .diskFull: t("news_disk_full_text")
        case .damaged: t("news_damaged_text")
        case .scannerGone: t("news_scanner_text")
        }
    }

    var icon: String {
        switch kind {
        case .shared: Icon.shared
        case .newDevice: "key"
        case .virus: Icon.virus
        case .diskLow, .diskFull: Icon.drive
        case .damaged: Icon.failed
        case .scannerGone: "exclamationmark.shield"
        case .unknown: Icon.bell
        }
    }

    var isTrouble: Bool { ![.shared, .newDevice, .unknown].contains(kind) }

    /// Whether there is something to open.
    var leads: Bool {
        switch kind {
        case .shared: item != nil
        case .virus: item != nil && folder != nil
        case .unknown: false
        default: true
        }
    }
}

/// What somebody should hear about, the newest first.
struct NewsScreen: View {
    @State private var older: [NewsList] = []
    /// Whatever is on the screen counts as seen. It still looks new until they leave.
    @State private var fresh: Set<String> = []

    var body: some View {
        let answer = raff.answers.news()
        List {
            if let first = answer.now {
                let all = ([first] + older).flatMap(\.news)
                if all.isEmpty { Nothing(t("news_none"), t("news_none_text")).listRowSeparator(.hidden) }
                ForEach(all, id: \.id) { one in
                    if one.leads { Button { open(one) } label: { row(one) }.buttonStyle(.plain) } else { row(one) }
                }
                if let next = (older.last ?? first).next {
                    Button(t("show_more")) { work { older.append(try await raff.answers.newsAfter(next)) } }
                }
            } else if let trouble = answer.trouble {
                TroubleNote(error: trouble) { await answer.load() }.listRowSeparator(.hidden)
            } else { RowBones(count: 6).listRowInsets(.init()).listRowSeparator(.hidden) }
        }
        .listStyle(.plain).scrollContentBackground(.hidden).background(Look.paper).navigationTitle(t("news")).navigationBarTitleDisplayMode(.inline)
        .pulls { await answer.load() }.task { await answer.load() }
        .task(id: answer.now?.news.first?.id) { await saw(answer) }
    }

    private func row(_ one: News) -> some View {
        let isNew = !one.isSeen || fresh.contains(one.id)
        let when = Words.line([Words.short(date(one.at)), one.ip.map { t("news_from", $0) }])
        return HStack(alignment: .top, spacing: 14) {
            Image(systemName: one.icon).foregroundStyle(one.isTrouble ? Look.danger : Look.accent).frame(width: 24)
            VStack(alignment: .leading, spacing: 3) {
                Text(one.title).fontWeight(isNew ? .semibold : .regular).foregroundStyle(Look.ink)
                if let text = one.text { Text(text).font(.subheadline).foregroundStyle(Look.mute) }
                Text(when).font(.footnote).foregroundStyle(Look.mute)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if isNew { Circle().fill(Look.accent).frame(width: 9, height: 9).padding(.top, 6).accessibilityLabel(t("news_new")) }
        }
        .contentShape(.rect).accessibilityElement(children: .combine)
    }

    /// They saw these, and everything before them.
    private func saw(_ answer: Answer<NewsList>) async {
        guard var list = answer.now, let first = list.news.first else { return }
        let new = list.news.filter { !$0.isSeen }
        if new.isEmpty { return }
        fresh.formUnion(new.map(\.id))
        guard (try? await raff.login.api.tell("POST", "news/seen", Seen(last: first.id))) != nil else { return }
        raff.files.unseen = 0
        for index in list.news.indices { list.news[index].isSeen = true }
        if answer.now?.news.first?.id == first.id { answer.set(list) }
    }

    /// Opens what it is about.
    private func open(_ one: News) {
        switch one.kind {
        case .newDevice: raff.open(.devices)
        // Its page says what happened, and can delete it.
        case .virus: if let id = one.item, let folder = one.folder { find(id, in: folder) }
        case .shared:
            guard let id = one.item, let name = one.name else { return }
            if one.isFolder { raff.open(.folder(id: id, name: name)) } else { find(id, in: "shared") }
        case .unknown: break
        case .diskLow, .diskFull, .damaged, .scannerGone:
            if let account = raff.login.account { UIApplication.shared.open(account.address.appending(path: "admin/server")) }
        }
    }

    /// A file that this device may not know yet: the folder or list has it.
    private func find(_ id: String, in place: String) {
        work {
            var file = await raff.files.these([id]).first
            if file == nil {
                try await raff.files.load(place)
                file = await raff.files.these([id]).first
            }
            guard let file else { return raff.notices.tell(t("file_gone")) }
            if file.isZip, file.scan != .infected { raff.open(.zip(id: id, name: file.name, folder: "")) } else { raff.view(file, among: [file]) }
        }
    }
}
