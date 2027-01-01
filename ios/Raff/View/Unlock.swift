import PDFKit
import SwiftUI

/// What iOS cannot show itself, as a PDF: letters and slides of LibreOffice. The server makes it. It may have been behind
/// a password, so it is only in memory.
struct MadePage: View {
    let item: Entry
    let mark: Mark?
    @State private var pages: Data?
    @State private var trouble: (any Error)?
    @State private var password: String?
    @State private var tries = 0
    static let papers: Set = ["odt", "odp"]

    var body: some View {
        Group {
            if let pages {
                PdfPage(mark: mark) { PDFDocument(data: pages) }
            } else if let trouble, statusOf(trouble) == 423 {
                Unlock(wasWrong: password != nil) { password = $0; await load() }
            } else if let trouble {
                if statusOf(trouble) == 404 || raff.copies.have(item) != nil {
                    Loaded(item: item) { OtherPage(item: item, file: $0) }
                } else { TroubleNote(error: trouble) { self.trouble = nil; tries += 1 } }
            } else {
                Loading(item: item, part: nil)
            }
        }
        .task(id: "\(item.version ?? "") \(tries)") { await load() }
    }

    private func load() async {
        do {
            pages = try await raff.login.api.patient().data("files/\(item.id)/pdf", ["version": item.version], password: password)
            trouble = nil
        } catch { if !isCancelled(error) { trouble = error } }
    }
}

/// Asks for the password of a file. It is forgotten when the file is closed.
struct Unlock: View {
    let wasWrong: Bool
    /// It comes back when the server answered.
    let send: (String) async -> Void
    @State private var password = ""
    @State private var isBusy = false
    @FocusState private var isTyping: Bool

    var body: some View {
        VStack(spacing: 18) {
            Text(t("pdf_locked")).font(.headline).foregroundStyle(Look.ink).multilineTextAlignment(.center).accessibilityAddTraits(.isHeader)
            SecureField(t("password"), text: $password)
                .submitLabel(.go).focused($isTyping).onSubmit(go)
                .padding(14).background(Look.paper, in: .rect(cornerRadius: 12))
                .overlay { RoundedRectangle(cornerRadius: 12).stroke(isTyping ? Look.accent : Look.field) }
            if wasWrong, !isBusy { Text(t("pdf_wrong_password")).font(.subheadline).foregroundStyle(Look.danger) }
            MainButton(t("open"), isBusy: isBusy, action: go).disabled(password.isEmpty)
        }
        .frame(maxWidth: 340).padding(24).frame(maxWidth: .infinity, maxHeight: .infinity)
        .onAppear { isTyping = true }
    }

    private func go() {
        guard !password.isEmpty, !isBusy else { return }
        isBusy = true
        Task {
            await send(password)
            isBusy = false
        }
    }
}
