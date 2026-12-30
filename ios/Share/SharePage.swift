import LocalAuthentication
import SwiftUI

/// What comes, where it goes, and one button.
struct SharePage: View {
    let given: Given
    let close: () -> Void
    /// The folder that somebody chose the last time.
    @State private var folder = Common.get(Above.self, "handed to")
    @State private var way: [Above] = []
    @State private var isOpen = !Common.isLocked
    @State private var isBusy = false
    /// They saw that some could not be read.
    @State private var isTold = false
    @State private var trouble: (any Error)?

    var body: some View {
        NavigationStack(path: $way) {
            Group {
                if Common.account == nil || Keychain.read("key") == nil {
                    Nothing(t("share_logged_out"))
                } else if !isOpen {
                    Nothing(title: t("locked")) { MainButton(t("lock_title"), action: open).frame(width: 220) }.task { open() }
                } else {
                    page
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity).background(Look.ground)
            .navigationTitle(t("given_title")).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(t("cancel")) { given.forget(); close() } } }
            .navigationDestination(for: Above.self) { ShareFolder(folder: $0, way: $way) { (folder, way) = ($0, []); send() } }
        }
        .themed()
    }

    private var place: Above { folder ?? Above(id: Common.account?.folder ?? "", name: t("my_files")) }

    private var page: some View {
        Groups {
            Section {
                ForEach(given.all.sorted { $0.isLost && !$1.isLost }.prefix(4)) { row($0) }
                if given.all.count > 4 { Text(t("count_more", given.all.count - 4)).foregroundStyle(Look.mute) }
            }
            Section(t("share_folder")) {
                // An empty way begins at the places where files can be.
                NavigationLink(value: Above(id: "", name: t("upload_to"))) { FolderLabel(name: place.name) }.disabled(isBusy)
            }
        }
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 8) {
                if given.isEmpty { Text(t(given.all.isEmpty ? "share_only_files" : "share_lost")).font(.footnote).foregroundStyle(Look.mute) }
                if given.lost > 0, !given.isEmpty { Text(t("share_lost_some", given.lost)).font(.footnote).foregroundStyle(Look.danger) }
                if let trouble { Text(explain(trouble)).font(.footnote).foregroundStyle(Look.danger) }
                MainButton(t("upload"), isBusy: isBusy, action: send).disabled(isBusy || given.isEmpty)
            }
            .padding(16).background(.bar)
        }
    }

    @ViewBuilder private func row(_ one: Given.One) -> some View {
        if let file = one.file {
            HStack(spacing: 12) {
                FileIcon(kind: kindOf(file.path, nil), size: 32)
                Text(file.path).foregroundStyle(Look.ink).oneLine()
                Spacer(minLength: 8)
                Text(Words.size(file.bytes)).font(.footnote).foregroundStyle(Look.mute)
            }
        } else if one.isLost {
            Label(one.name ?? t("share_lost"), systemImage: Icon.failed).foregroundStyle(Look.danger)
        } else {
            Bones { HStack(spacing: 12) { Bone(width: 32, height: 32); Bone(width: 170) } }
        }
    }

    private func send() {
        if isBusy { return }
        (isBusy, trouble) = (true, nil)
        Task {
            await given.isRead()
            if given.isEmpty || (given.lost > 0 && !isTold) { return (isBusy, isTold) = (false, true) }
            do {
                try await given.send(to: place.id)
                Common.set("handed to", folder)
                close()
            } catch {
                (isBusy, trouble) = (false, error)
                // The folder of the last time can be gone.
                if [403, 404].contains(statusOf(error)) { folder = nil }
            }
        }
    }

    private func open() {
        Task {
            let question = LAContext()
            // Without a code on this iPhone there is nothing to ask for.
            guard question.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) else { return isOpen = true }
            isOpen = (try? await question.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: t("lock_title"))) == true
        }
    }
}
