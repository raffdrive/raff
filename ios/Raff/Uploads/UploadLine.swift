import SwiftUI

/// What is on its way stands together in one line at the bottom, wherever somebody is.
struct UploadLine: View {
    @State private var showsAll = false
    @Environment(\.scenePhase) private var phase

    var body: some View {
        let uploads = raff.uploads
        let now = uploads.now
        if now.isShown {
            VStack(spacing: 8) {
                HStack(spacing: 4) {
                    Button { showsAll = true } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(now.name ?? now.title).font(.subheadline.weight(.medium)).foregroundStyle(Look.ink).lineLimit(1).truncationMode(.middle)
                            let more = now.name != nil && now.isOver ? now.title : now.more
                            if now.failed > 0 {
                                Text(t("upload_failed", now.failed)).font(.footnote).foregroundStyle(Look.danger).lineLimit(1)
                            } else if !more.isEmpty {
                                // Always one line: it says something new every second, and everything above would jump.
                                Text(more).font(.footnote.monospacedDigit()).foregroundStyle(Look.mute).lineLimit(1)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    if !now.isOver, now.reading == nil {
                        button(now.isPaused ? Icon.play : Icon.pause, t(now.isPaused ? "upload_go_on" : "upload_pause")) {
                            now.isPaused ? uploads.goOn() : uploads.pause()
                        }
                    }
                    button(Icon.close, t(now.isOver ? "close" : "upload_stop")) {
                        if now.isOver, now.failed == 0 { Task { await uploads.clearIfOver() } } else { uploads.isStopping = true }
                    }
                }
                Mosaic(done: now.reading == nil ? now.part : 0)
            }
            .padding(.leading, 16).padding(.trailing, 8).padding(.vertical, 10).background(.bar)
            .overlay(alignment: .top) { Divider() }
            // Nothing to do and nothing to read any more: it goes away by itself, once somebody saw it.
            .task(id: now.isOver && now.failed == 0 && !showsAll && phase == .active) {
                guard now.isOver, now.failed == 0, !showsAll, phase == .active else { return }
                try? await Task.sleep(for: .seconds(6))
                if !Task.isCancelled { await uploads.clearIfOver() }
            }
            .sheet(isPresented: $showsAll) { UploadList().sheeted() }
        }
    }

    private func button(_ icon: String, _ says: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Image(systemName: icon).foregroundStyle(Look.mute).frame(width: 44, height: 44).contentShape(.rect) }
            .buttonStyle(.plain).accessibilityLabel(says)
    }
}

/// The bar stands under every main place, but a question is asked once, for all of them.
struct UploadQuestions: ViewModifier {
    @State private var asks = false

    func body(content: Content) -> some View {
        @Bindable var uploads = raff.uploads
        let now = uploads.now
        content
            .onChange(of: isTaken, initial: true) { asks = isTaken }
            .confirmationDialog(t(now.isOver ? "upload_drop_title" : "upload_stop_title"), isPresented: $uploads.isStopping, titleVisibility: .visible) {
                Button(t(now.isOver ? "upload_drop" : "upload_stop"), role: .destructive) { Task { await uploads.cancel() } }
                Button(t(now.isOver ? "upload_drop_not" : "upload_keep"), role: .cancel) {}
            } message: { Text(now.isOver ? t("upload_failed", now.failed) : t("upload_stop_text")) }
            // An alert, because a press beside it must not decide anything.
            .alert(t("taken_title", now.taken, now.takenNames.first ?? ""), isPresented: $asks) {
                Button(t("taken_new_version")) { answer(.newVersion) }
                Button(t("taken_both")) { answer(.keepBoth) }
                Button(t("taken_skip")) { answer(.skip) }
            } message: { if now.taken > 1 { Text(now.takenNames.prefix(3).joined(separator: ", ") + (now.taken > 3 ? " …" : "")) } }
    }

    /// It waits until nothing else is open above it.
    private var isTaken: Bool { raff.uploads.now.taken > 0 && raff.uploads.now.reading == nil && raff.viewing == nil && raff.asked == nil }

    private func answer(_ how: IfExists) {
        Task {
            await raff.uploads.answer(how)
            // Another one may have come meanwhile.
            asks = isTaken
        }
    }
}

private struct UploadList: View {
    @State private var all: [Upload]?
    @Environment(\.dismiss) private var close

    var body: some View {
        let now = raff.uploads.now
        NavigationStack {
            Groups {
                Section {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(now.more).font(.subheadline.monospacedDigit()).foregroundStyle(Look.mute)
                        Mosaic(done: now.part)
                    }
                }
                if now.failed > 0 { Section { Button(t("try_again")) { raff.uploads.tryAgain() } } }
                ForEach(all ?? []) { one in
                    HStack(spacing: 12) {
                        FileIcon(isFolder: one.isFolder, kind: kindOf(one.name, nil), size: 32)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(one.name).oneLine()
                            Text(one.why ?? says(one.step)).font(.footnote).foregroundStyle(one.step == .failed ? Look.danger : Look.mute)
                        }
                    }
                }
            }
            .navigationTitle(now.title).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(t("close"), systemImage: Icon.close) { close() } } }
        }
        .presentationDetents([.medium, .large])
        .task {
            while !Task.isCancelled {
                let new = await raff.uploads.list()
                if new != all { all = new }
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }

    private func says(_ step: Step) -> String {
        switch step {
        case .new, .ready, .asked: t("step_waiting")
        case .sending: t("step_now")
        case .done: t("step_done")
        case .same: t("upload_nothing")
        case .skipped: t("step_skipped")
        case .failed: t("step_failed")
        }
    }
}
