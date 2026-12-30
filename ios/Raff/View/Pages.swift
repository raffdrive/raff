import PDFKit
import QuickLook
import SwiftUI
import WebKit

/// A PDF, with the words marked that somebody searched for.
struct PdfPage: UIViewRepresentable {
    let file: URL
    let mark: Mark?

    func makeUIView(context: Context) -> PDFView {
        let view = PDFView()
        view.autoScales = true
        view.displayMode = .singlePageContinuous
        view.backgroundColor = UIColor(Look.panel)
        view.document = PDFDocument(url: file)
        Task { show(in: view) }
        return view
    }

    func updateUIView(_ view: PDFView, context: Context) {}

    private func show(in view: PDFView) {
        guard let mark, let document = view.document else { return }
        // Only the page that the search named, so a long book does not take long.
        guard let page = document.page(at: max(0, (mark.page ?? 1) - 1)), let text = page.string as NSString? else { return }
        var found: [PDFSelection] = []
        for word in Set(mark.words) where !word.isEmpty {
            var at = text.range(of: word, options: [.caseInsensitive, .diacriticInsensitive])
            while at.location != NSNotFound, found.count < 100 {
                if let one = page.selection(for: at) { one.color = UIColor(Look.gold).withAlphaComponent(0.5); found.append(one) }
                let next = NSMaxRange(at)
                at = text.range(of: word, options: [.caseInsensitive, .diacriticInsensitive], range: NSRange(location: next, length: text.length - next))
            }
        }
        view.highlightedSelections = found
        if let first = found.first { view.go(to: first) } else { view.go(to: page) }
    }
}

/// What iOS can show itself: tables, documents, presentations and many more. It needs no network for that.
struct OtherPage: View {
    let item: Entry
    let file: URL
    @State private var isThere = false
    @State private var isStrange = false
    private static let papers: Set = ["docx", "doc", "xlsx", "xls", "pptx", "ppt", "pages", "numbers", "key", "rtf"]

    var body: some View {
        if Self.papers.contains(endingOf(item.name)), !isStrange, !hasPassword {
            // The preview of iOS shows a black page and a circle first. Here its picture stays until the page is there.
            ZStack {
                PaperPage(file: file, isTable: item.what == .sheet, isThere: $isThere, isStrange: $isStrange).opacity(isThere ? 1 : 0)
                if !isThere { Loading(item: item, part: 1).transition(.opacity) }
            }
            .animation(.easeOut(duration: 0.15), value: isThere)
            .task {
                try? await Task.sleep(for: .seconds(15))
                if !Task.isCancelled, !isThere { isStrange = true }
            }
        } else if QLPreviewController.canPreview(file as NSURL) {
            Preview(file: file)
        } else {
            Nothing(title: item.name, text: t("no_preview")) {
                Button(t("open_with"), systemImage: Icon.openWith) { raff.actions.send([item]) }.buttonStyle(.bordered)
            }
        }
    }

    /// A new document is a zip. With a password on it, it is packed like the old ones, and only the preview of iOS asks for it.
    private var hasPassword: Bool {
        guard ["docx", "xlsx", "pptx"].contains(endingOf(item.name)) else { return false }
        return (try? FileHandle(forReadingFrom: file).read(upToCount: 4)) == Data([0xD0, 0xCF, 0x11, 0xE0])
    }

    private struct Preview: UIViewControllerRepresentable {
        let file: URL
        func makeCoordinator() -> Source { Source(file) }
        func makeUIViewController(context: Context) -> QLPreviewController {
            let screen = QLPreviewController()
            screen.dataSource = context.coordinator
            return screen
        }
        func updateUIViewController(_ screen: QLPreviewController, context: Context) {}
    }

    final class Source: NSObject, QLPreviewControllerDataSource {
        private let file: URL
        init(_ file: URL) { self.file = file }
        func numberOfPreviewItems(in controller: QLPreviewController) -> Int { 1 }
        func previewController(_ controller: QLPreviewController, previewItemAt index: Int) -> any QLPreviewItem { file as NSURL }
    }
}

/// Documents, tables and presentations, as the browser engine of iOS draws them. It runs nothing that is in them.
private struct PaperPage: UIViewRepresentable {
    let file: URL
    let isTable: Bool
    @Binding var isThere: Bool
    /// It cannot show this one. Then the preview of iOS tries.
    @Binding var isStrange: Bool

    /// iOS makes a page out of a table. A small one would lie in a corner, with letters that nobody can read, so it becomes as
    /// wide as the screen. Several sheets are pages below a row of tabs.
    private static let tables = """
        const page = document.documentElement
        const fit = () => {
          page.style.zoom = 1
          const wide = Math.max(...[...document.querySelectorAll('table')].map(t => t.getBoundingClientRect().right))
          if (wide > 0) page.style.zoom = Math.min(2.6, Math.max(1.3, (page.clientWidth - 8) / wide))
        }
        if (window === top) document.querySelector('meta[name=viewport]')?.setAttribute('content', 'width=device-width, initial-scale=1, maximum-scale=4')
        fit()
        addEventListener('resize', fit)
        """

    func makeCoordinator() -> Watcher { Watcher(self) }

    func makeUIView(context: Context) -> WKWebView {
        let how = WKWebViewConfiguration()
        // The tabs of a table need the script that iOS writes for them. Such a page gets nothing from the network.
        how.defaultWebpagePreferences.allowsContentJavaScript = isTable
        how.websiteDataStore = .nonPersistent()
        if isTable { how.userContentController.addUserScript(WKUserScript(source: Self.tables, injectionTime: .atDocumentEnd, forMainFrameOnly: false)) }
        let view = WKWebView(frame: .zero, configuration: how)
        view.navigationDelegate = context.coordinator
        view.isFindInteractionEnabled = true
        view.loadFileURL(file, allowingReadAccessTo: file)
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}

    final class Watcher: NSObject, WKNavigationDelegate {
        private let page: PaperPage
        init(_ page: PaperPage) { self.page = page }

        func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) { page.isThere = true }
        func webView(_ view: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) { page.isStrange = true }
        func webView(_ view: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) { page.isStrange = true }
        func webViewWebContentProcessDidTerminate(_ view: WKWebView) { page.isStrange = true }

        func webView(_ view: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
            guard let url = action.request.url, action.navigationType == .linkActivated, url.scheme != "file" else { return .allow }
            if ["http", "https", "mailto"].contains(url.scheme) { await UIApplication.shared.open(url) }
            return .cancel
        }
    }
}

/// A text, or the beginning of a very long one.
struct TextPage: View {
    let item: Entry
    let file: URL
    let mark: Mark?
    @State private var text: NSAttributedString?
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        VStack(spacing: 0) {
            if let text { Letters(text: text, mark: mark) } else { Bones { VStack(alignment: .leading, spacing: 12) { ForEach(0..<12, id: \.self) { Bone(width: 120 + CGFloat($0 * 53 % 180), height: 11) } }.padding(20).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading) } }
            if item.bytes > Self.most { Text(t("text_more")).font(.footnote).foregroundStyle(Look.mute).padding(12) }
        }
        .task(id: [file.path(percentEncoded: false), "\(size)"]) { text = await read(isMarkdown: item.isMarkdown) }
    }

    private nonisolated static let most = 1_000_000

    @concurrent private nonisolated func read(isMarkdown: Bool) async -> NSAttributedString {
        let bytes = (try? FileHandle(forReadingFrom: file).read(upToCount: Self.most)) ?? Data()
        var used: NSString?
        if String(data: bytes, encoding: .utf8) == nil { NSString.stringEncoding(for: bytes, encodingOptions: nil, convertedString: &used, usedLossyConversion: nil) }
        let text = used as String? ?? String(decoding: bytes, as: UTF8.self)
        let style = NSMutableParagraphStyle()
        (style.lineSpacing, style.baseWritingDirection) = (3, .natural)
        if isMarkdown { return markdown(text, style) }
        let font = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .monospacedSystemFont(ofSize: 13, weight: .regular))
        return NSAttributedString(string: text, attributes: [.font: font, .paragraphStyle: style, .foregroundColor: UIColor.label])
    }

    /// Headings, lists and bold words. It stays a text, so tables and pictures stay as they are written.
    private nonisolated func markdown(_ text: String, _ style: NSParagraphStyle) -> NSAttributedString {
        let whole = NSMutableAttributedString()
        var isCode = false
        for line in text.components(separatedBy: "\n") {
            if line.hasPrefix("```") { isCode.toggle(); continue }
            let level = isCode ? 0 : line.prefix { $0 == "#" }.count
            let isHeading = (1...6).contains(level) && line.dropFirst(level).first == " "
            let kind: UIFont.TextStyle = isHeading ? [.title1, .title2, .title3][min(level, 3) - 1] : .body
            var font = UIFont.preferredFont(forTextStyle: kind)
            if isHeading, let bold = font.fontDescriptor.withSymbolicTraits(.traitBold) { font = UIFont(descriptor: bold, size: 0) }
            if isCode { font = .monospacedSystemFont(ofSize: 13, weight: .regular) }
            var words = isHeading ? String(line.dropFirst(level + 1)) : line
            if !isCode, let bullet = words.range(of: #"^\s*[-*+] "#, options: .regularExpression) { words.replaceSubrange(bullet, with: words[bullet].dropLast(2) + "•  ") }
            let how = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
            let read = isCode ? AttributedString(words) : (try? AttributedString(markdown: words, options: how)) ?? AttributedString(words)
            for run in read.runs {
                var its = font
                if run.inlinePresentationIntent?.contains(.stronglyEmphasized) == true, let bold = font.fontDescriptor.withSymbolicTraits(.traitBold) { its = UIFont(descriptor: bold, size: 0) }
                if run.inlinePresentationIntent?.contains(.code) == true { its = .monospacedSystemFont(ofSize: font.pointSize * 0.9, weight: .regular) }
                var all: [NSAttributedString.Key: Any] = [.font: its, .paragraphStyle: style, .foregroundColor: UIColor.label]
                if let link = run.link { all[.link] = link }
                whole.append(NSAttributedString(string: String(read[run.range].characters), attributes: all))
            }
            whole.append(NSAttributedString(string: "\n", attributes: [.font: font]))
        }
        return whole
    }
}

/// Long texts are quick in here, and somebody can select and search in them.
private struct Letters: UIViewRepresentable {
    let text: NSAttributedString
    let mark: Mark?

    func makeUIView(context: Context) -> UITextView {
        let view = UITextView()
        (view.isEditable, view.alwaysBounceVertical, view.isFindInteractionEnabled) = (false, true, true)
        view.backgroundColor = .clear
        view.textContainerInset = UIEdgeInsets(top: 16, left: 14, bottom: 40, right: 14)
        view.tintColor = UIColor(Look.accent)
        return view
    }

    func updateUIView(_ view: UITextView, context: Context) {
        guard view.attributedText.length != text.length || view.attributedText.string != text.string else { return }
        let marked = NSMutableAttributedString(attributedString: text)
        var first: NSRange?
        for word in Set(mark?.words ?? []) where !word.isEmpty {
            var at = NSRange(location: 0, length: 0)
            for _ in 0..<200 {
                let rest = NSRange(location: NSMaxRange(at), length: marked.length - NSMaxRange(at))
                at = (marked.string as NSString).range(of: word, options: [.caseInsensitive, .diacriticInsensitive], range: rest)
                if at.location == NSNotFound { break }
                marked.addAttributes([.backgroundColor: UIColor(Look.gold), .foregroundColor: UIColor(Look.goldInk)], range: at)
                if first.map({ at.location < $0.location }) ?? true { first = at }
            }
        }
        view.attributedText = marked
        if let first { Task { view.scrollRangeToVisible(first) } }
    }
}
