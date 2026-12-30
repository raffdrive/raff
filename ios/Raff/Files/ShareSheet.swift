import SwiftUI

extension Access {
    /// Neither a person nor a group may open it, but whoever has the public link.
    var isLink: Bool { person == nil && group == nil }
}

extension Level {
    static let given: [Level] = [.view, .edit, .manage]
    var name: String {
        switch self {
        case .edit: t("level_edit")
        case .manage: t("level_manage")
        case .owner: t("level_owner")
        case .view, .unknown: t("level_view")
        }
    }
}

/// Who may open it.
struct ShareSheet: View {
    let id: String
    let name: String
    @State private var typed = ""
    @State private var found: [Somebody]?
    @State private var level = Level.view
    @State private var trouble: String?
    @FocusState private var isTyping: Bool

    var body: some View {
        let access = raff.answers.access(id)
        Groups {
            Section {
                TextField(t("share_with"), text: $typed, prompt: Text(t("share_with"))).focused($isTyping).autocorrectionDisabled().textInputAutocapitalization(.never)
                Picker(t("share_level"), selection: $level) { ForEach(Level.given, id: \.self) { Text($0.name) } }
                if let found {
                    let new = found.filter { one in access.now?.contains { $0.person == one.id || $0.group == one.id } != true }
                    ForEach(new.prefix(6), id: \.id) { one in
                        Button { add(one) } label: {
                            HStack {
                                RowLabel(one.isGroup ? Icon.shared : "person", one.name, one.email ?? t("group"))
                                Spacer()
                                Text(t("add")).foregroundStyle(Look.accent)
                            }
                        }
                    }
                    if new.isEmpty { Text(t("share_nobody")).foregroundStyle(Look.mute) }
                }
                if let trouble { Text(trouble).foregroundStyle(Look.danger) }
            } footer: { Text(t("share_search")) }
            Section(t("seen_by")) { seen(access) }
            PublicLinkPart(item: id) { isTyping = false }
        }
        .scrollDismissesKeyboard(.interactively)
        .navigationTitle(t("share_title", name))
        .task { await access.load() }
        .task(id: typed) {
            let text = typed.trimmingCharacters(in: .whitespaces)
            if text.isEmpty { return found = nil }
            try? await Task.sleep(for: .milliseconds(150))
            do { (found, trouble) = (try await raff.login.api.get("somebody", ["text": text]), nil) } catch { if !isCancelled(error) { trouble = explain(error) } }
        }
    }

    @ViewBuilder private func seen(_ access: Answer<[Access]>) -> some View {
        if let lines = access.now {
            ForEach(lines, id: \.id) { line in
                let isMe = line.person == raff.login.account?.id
                let name = line.isLink ? t("anyone_with_link") : isMe ? t("name_you", line.name) : line.name
                let label = RowLabel(line.isLink ? Icon.link : line.group != nil ? Icon.shared : "person", name, line.isHere || line.level == .owner ? nil : t("share_above"))
                if line.isLink || !line.isHere || line.level == .owner {
                    LabeledContent { Text(line.level.name) } label: { label }
                } else {
                    Beside {
                        label
                        Spacer()
                        Menu {
                            Picker(t("level_of", line.name), selection: Binding { line.level } set: { change(line, $0) }) {
                                ForEach(Level.given, id: \.self) { Text($0.name) }
                            }
                            Button(t("take_access", line.name), systemImage: Icon.close, role: .destructive) { take(line) }
                        } label: { Text(line.level.name).finger() }
                            .accessibilityLabel(t("level_of", line.name)).accessibilityValue(line.level.name)
                    }
                }
            }
        } else if let trouble = access.trouble {
            Text(explain(trouble)).foregroundStyle(Look.danger)
        } else {
            Bones { RowLabel("person", "Somebody").redacted(reason: .placeholder) }
        }
    }

    private func add(_ one: Somebody) {
        (typed, isTyping) = ("", false)
        let new = Access(group: one.isGroup ? one.id : nil, id: one.id, isHere: true, level: level, name: one.name, person: one.isGroup ? nil : one.id)
        send({ $0 + [new] }) { try await $0.tell("PUT", "items/\(id)/access", Give(group: new.group, level: new.level, person: new.person)) }
    }

    private func change(_ line: Access, _ level: Level) {
        send({ $0.map { var it = $0; if it.id == line.id { it.level = level }; return it } }) {
            try await $0.tell("PUT", "items/\(id)/access", Give(group: line.group, level: level, person: line.person))
        }
    }

    private func take(_ line: Access) {
        send({ $0.filter { $0.id != line.id } }) { try await $0.tell("DELETE", "items/\(id)/access/\(line.id)") }
    }

    /// Shows it at once, and then the server hears of it.
    private func send(_ now: ([Access]) -> [Access], _ send: @escaping (Api) async throws -> Void) {
        let access = raff.answers.access(id)
        access.set(access.now.map(now))
        trouble = nil
        Task {
            do { try await send(raff.login.api) } catch { trouble = explain(error) }
            await access.load()
            try? await raff.files.askNow()
        }
    }
}

/// For everybody who has it, without an account.
private struct PublicLinkPart: View {
    let item: String
    /// The keyboard would lie over the new link.
    let onMade: () -> Void
    @State private var isBusy = false
    @State private var isKnown = false
    @State private var isEnding = false
    @State private var isTyping = false
    @State private var isOpening = false
    @State private var isLasting = false
    @State private var password = ""
    @State private var trouble: String?

    var body: some View {
        let answer = raff.answers.link(item)
        Section {
            if let trouble { Text(trouble).foregroundStyle(Look.danger) }
            if let known = answer.now, let link = known {
                HStack {
                    Text(link.address).lineLimit(1).truncationMode(.middle).foregroundStyle(Look.mute)
                    Spacer()
                    Button(t("copy_link"), systemImage: Icon.copy) { raff.actions.copy(link.address) }.labelStyle(.iconOnly).buttonStyle(.borderless).finger()
                    if let url = URL(string: link.address) { ShareLink(item: url).labelStyle(.iconOnly).buttonStyle(.borderless).finger() }
                }
                let end = link.expiresAt.map(date)
                if let end, end < .now { Text(t("link_over")).foregroundStyle(Look.danger) }
                Toggle(isOn: Binding { link.hasPassword } set: { if $0 { (password, isTyping) = ("", true) } else { isOpening = true } }) {
                    RowLabel(Icon.password, t("password"), t(link.hasPassword ? "is_set" : "is_not_set"))
                }
                Toggle(isOn: Binding { end != nil } set: { if $0 { save(end: .some(.now + 7 * 86400)) } else { isLasting = true } }) {
                    RowLabel(Icon.expires, t("link_end"), end == nil ? t("never") : nil)
                }
                if let end {
                    DatePicker(t("link_end"), selection: Binding { end } set: { save(end: $0) }, in: Date.now..., displayedComponents: .date)
                }
                let times = link.opened == 0 ? t("link_opened_never") : t("link_opened_times", t("times", link.opened), link.lastOpenedAt.map { Words.short(date($0)) } ?? "")
                RowLabel(Icon.look, t("link_opened"), times)
                Button(t("public_link_remove"), role: .destructive) { isEnding = true }
            } else if answer.now != nil {
                Button(t("public_link_make")) { onMade(); save() }.disabled(isBusy)
            } else if let trouble = answer.trouble {
                Text(explain(trouble)).foregroundStyle(Look.danger)
            } else {
                Bones { Bone(width: 180, height: 16) }
            }
        } header: {
            // On the whole section, every line would ask.
            Text(t("public_link"))
                .task { await answer.load() }
                .confirmationDialog(t("public_link_remove_title"), isPresented: $isEnding, titleVisibility: .visible) {
                    Button(t("public_link_remove"), role: .destructive, action: remove)
                } message: { Text(t("public_link_remove_text")) }
                .confirmationDialog(t("link_open_title"), isPresented: $isOpening, titleVisibility: .visible) {
                    Button(t("link_open_yes"), role: .destructive) { save(password: "") }
                } message: { Text(t("link_open_text")) }
                .confirmationDialog(t("link_lasting_title"), isPresented: $isLasting, titleVisibility: .visible) {
                    Button(t("link_lasting_yes"), role: .destructive) { save(end: .some(nil)) }
                } message: { Text(t("link_lasting_text")) }
                .alert(t("link_password"), isPresented: $isTyping) {
                    TextField(t("password"), text: $password).textInputAutocapitalization(.never).autocorrectionDisabled()
                    Button(t("save")) { save(password: password) }.disabled(password.count < 6)
                    Button(t("cancel"), role: .cancel) {}
                } message: { Text(t("link_password_hint")) }
        } footer: { Text(t("public_link_text")) }
    }

    /// What is not said stays as it is.
    private func save(password: String? = nil, end: Date?? = nil) {
        var rules: [String: String?] = [:]
        if let password { rules["password"] = password }
        // The whole day still counts, where this person is.
        if let end { rules["expiresAt"] = .some(end.map { Calendar.current.startOfDay(for: $0).addingTimeInterval(86399).formatted(.iso8601) }) }
        change { try await $0.put("items/\(item)/link", rules) }
    }

    private func remove() {
        change { try await $0.tell("DELETE", "items/\(item)/link"); return nil }
    }

    private func change(_ send: @escaping (Api) async throws -> PublicLink?) {
        (isBusy, trouble) = (true, nil)
        Task {
            defer { isBusy = false }
            do {
                raff.answers.link(item).set(.some(try await send(raff.login.api)))
                await raff.answers.access(item).load()
                try? await raff.files.askNow()
            } catch { trouble = explain(error) }
        }
    }
}

extension Api {
    @concurrent func put<T: Decodable & Sendable>(_ path: String, _ body: some Encodable & Sendable) async throws -> T {
        var request = request(at(path), "PUT")
        request.httpBody = try JSONEncoder().encode(body)
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        return try Self.read(try await send(request).0)
    }
}
