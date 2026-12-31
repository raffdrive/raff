import SwiftUI

/// Who is logged in and where, and how this app looks. Everything else about an account is on the website.
struct SettingsScreen: View {
    @State private var isLeaving = false
    /// Files that other apps gave us, and that are not on the server yet.
    @State private var outside = 0

    var body: some View {
        @Bindable var choices = raff.choices
        Groups {
            if let account = raff.login.account {
                Section {
                    HStack(spacing: 14) {
                        Badge(name: account.name, size: 44)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(account.name).font(.headline).foregroundStyle(Look.ink)
                            Text(account.email).font(.subheadline).foregroundStyle(Look.mute)
                        }
                    }
                    if let drive = raff.files.drives.first(where: \.isMine) {
                        let used = Words.size(drive.usedBytes)
                        NavigationLink(value: Place.storage) {
                            RowLabel(Icon.drive, t("storage"), drive.limitBytes.map { t("used_of", used, Words.size($0)) } ?? t("used_only", used))
                        }
                    }
                    NavigationLink(value: Place.devices) { RowLabel(Icon.computer, t("devices")) }
                    Link(destination: account.address.appending(path: "settings")) {
                        HStack {
                            RowLabel(Icon.website, t("on_the_website"), account.address.host())
                            Spacer()
                            Image(systemName: Icon.website).foregroundStyle(Look.mute).accessibilityHidden(true)
                        }
                    }
                }
            }
            Section(t("this_app")) {
                Picker(selection: $choices.now.theme) {
                    ForEach(Theme.allCases, id: \.self) { Text($0.name) }
                } label: { RowLabel("circle.lefthalf.filled", t("theme")) }
                    // It would keep its old colour.
                    .id(choices.now.hue)
                VStack(alignment: .leading, spacing: 12) {
                    RowLabel("paintpalette", t("hue"))
                    HStack(spacing: 10) {
                        ForEach(Hue.allCases, id: \.self) { hue in
                            let isOn = choices.now.hue == hue
                            Button { choices.now.hue = hue } label: {
                                Circle().fill(hue.colours.button).frame(width: 32, height: 32)
                                    .overlay { if isOn { Image(systemName: Icon.check).font(.footnote.bold()).foregroundStyle(.white) } }
                                    .frame(width: 44, height: 44).contentShape(.circle).overlay { if isOn { Circle().stroke(hue.colours.accent, lineWidth: 2) } }
                            }
                            .buttonStyle(.plain).accessibilityLabel(hue.name).accessibilityAddTraits(isOn ? .isSelected : [])
                        }
                    }
                }
                .padding(.vertical, 4)
                if let settings = URL(string: UIApplication.openSettingsURLString) {
                    let code = Bundle.main.preferredLocalizations.first ?? "en"
                    // iOS has its own list of languages for every app.
                    Link(destination: settings) {
                        LabeledContent { Text(Locale.current.localizedString(forLanguageCode: code)?.capitalized ?? code) } label: { RowLabel("globe", t("languages")) }
                    }
                }
                PushSwitch()
                LockSwitch()
            }
            VersionRows()
            Section {
                Button(role: .destructive) {
                    Task {
                        outside = await FilesDoor.waiting() + Handed.waiting
                        isLeaving = true
                    }
                } label: { Label(t("log_out"), systemImage: Icon.logOut).foregroundStyle(Look.danger) }
            }
        }
        .navigationTitle(t("settings")).navigationBarTitleDisplayMode(.inline)
        .confirmationDialog(t("log_out_title"), isPresented: $isLeaving, titleVisibility: .visible) {
            Button(t("log_out"), role: .destructive) { Task { await raff.login.logOut() } }
        } message: {
            let now = raff.uploads.now
            let waiting = now.all - now.finished + now.failed + outside
            Text(t("log_out_text") + (waiting > 0 ? " " + t("log_out_uploads", waiting) : ""))
        }
    }
}

/// Which version this app and the server have, and whether there is a newer one.
private struct VersionRows: View {
    var body: some View {
        let answer = raff.answers.versions()
        let newest = answer.now?.newest
        Section(t("version")) {
            row(Icon.kept, t("version_app"), Api.version, newest?.app ?? newest?.version, newest?.link, newest?.forApp == true).task { await answer.load() }
            row("server.rack", t("server"), answer.now?.server ?? " ", newest?.version, newest?.link, newest?.forServer == true)
        }
    }

    @ViewBuilder private func row(_ icon: String, _ name: String, _ now: String, _ newest: String?, _ link: String?, _ isOld: Bool) -> some View {
        if isOld, let newest, let link = link.flatMap(URL.init) {
            Link(destination: link) {
                HStack {
                    RowLabel(icon, name, t("version_newer", now, newest))
                    Spacer()
                    Text(t("whats_new"))
                }
            }
        } else { RowLabel(icon, name, newest == nil ? now : t("version_newest", now)) }
    }
}

/// Everywhere they are logged in, and what opens the files as a network drive.
struct DevicesScreen: View {
    @State private var ending: Device?
    @State private var isEnding = false
    @State private var isEndingOthers = false

    var body: some View {
        let answer = raff.answers.devices()
        Groups {
            Section {
                if let devices = answer.now {
                    let sorted = devices.filter(\.current) + devices.filter { !$0.current }
                    ForEach(sorted, id: \.id) { one in
                        row(one).swipeActions {
                            if !one.current { Button(t(one.isProgram ? "remove" : "log_out")) { (ending, isEnding) = (one, true) }.tint(Look.dangerFill) }
                        }
                    }
                    if sorted.count > 2 { Button(t("log_out_others"), role: .destructive) { isEndingOthers = true } }
                } else if let trouble = answer.trouble {
                    TroubleNote(error: trouble) { await answer.load() }
                } else { RowBones(count: 2).listRowInsets(.init()) }
            } footer: { Text(t("devices_text")) }
        }
        .navigationTitle(t("devices")).navigationBarTitleDisplayMode(.inline)
        .pulls { await answer.load() }.task { await answer.load() }
        .confirmationDialog(t(ending?.isProgram == true ? "program_remove_title" : "log_out_device_title", ending?.name ?? ""), isPresented: $isEnding, titleVisibility: .visible) {
            Button(t(ending?.isProgram == true ? "remove" : "log_out"), role: .destructive) { if let ending { end("devices/\(ending.id)") } }
            // A program does not log in again, it is out for good.
        } message: { Text(t(ending?.isProgram == true ? "program_remove_text" : "log_out_device_text")) }
        .confirmationDialog(t("log_out_others_title"), isPresented: $isEndingOthers, titleVisibility: .visible) {
            Button(t("log_out"), role: .destructive) { end("devices") }
        } message: { Text(t("log_out_others_text")) }
    }

    private func end(_ path: String) {
        work {
            defer { Task { await raff.answers.devices().load() } }
            try await raff.login.api.tell("DELETE", path)
        }
    }

    private func row(_ one: Device) -> some View {
        let isPhone = one.name.contains(/Android|iPhone|iPad/) || one.kind == "android" || one.kind == "iphone"
        // Until then the address is the one of the browser that made the password.
        let isUnused = one.isProgram && one.lastUsedAt == one.createdAt
        let about = one.current ? Words.line([t("this_device"), one.lastIp])
            : isUnused ? t("program_unused") : Words.line([t("used", Words.short(date(one.lastUsedAt))), one.lastIp])
        return Beside {
            RowLabel(one.isProgram ? Icon.network : isPhone ? Icon.kept : Icon.computer, one.name, about)
            Spacer()
            if !one.current { Button { (ending, isEnding) = (one, true) } label: { Text(t(one.isProgram ? "remove" : "log_out")).frame(minHeight: 44).contentShape(.rect) }.buttonStyle(.borderless) }
        }
    }
}

extension Device {
    /// Something that opens the files as a network drive.
    var isProgram: Bool { kind == "webdav" }
}
