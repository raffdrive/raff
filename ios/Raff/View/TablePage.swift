import SwiftUI

/// A table that iOS cannot show well itself, such as a CSV. The server reads it, and every value looks as the file says.
struct TablePage: View {
    let item: Entry
    let mark: Mark?
    @State private var sheet = 0
    @State private var table: Sheet?
    /// Below it stands all of the value that somebody touched.
    @State private var chosen: Cell?
    @State private var trouble: (any Error)?
    @State private var tries = 0
    @State private var password: String?

    struct Cell: Equatable { var row, column: Int }

    var body: some View {
        Group {
            if let trouble, statusOf(trouble) == 423 {
                Unlock(wasWrong: password != nil) { password = $0; await load() }
            } else if let trouble {
                // Without the server, or with a file that it cannot read, iOS tries it.
                if statusOf(trouble) == 404 || raff.copies.have(item) != nil {
                    Loaded(item: item) { OtherPage(item: item, file: $0) }
                } else { TroubleNote(error: trouble) { self.trouble = nil; tries += 1 } }
            } else {
                VStack(spacing: 0) {
                    if let table, table.sheet == sheet {
                        if table.columns.isEmpty { Nothing(t("table_empty")).frame(maxHeight: .infinity) } else { Grid(table: table, chosen: $chosen) }
                        if let chosen { value(table.value(chosen)) }
                        if table.isCut { Text(t("table_more", table.rows.count - table.first)).font(.footnote).foregroundStyle(Look.mute).padding(12) }
                    } else {
                        Bones { VStack(spacing: 24) { ForEach(0..<14, id: \.self) { _ in HStack(spacing: 24) { Bone(); Bone(); Bone() } } }.padding(20).frame(maxHeight: .infinity, alignment: .top) }
                    }
                    if let names = table?.sheets, names.count > 1 { sheets(names) }
                }
            }
        }
        .task(id: "\(item.version ?? "") \(sheet) \(tries)") { await load() }
    }

    private func load() async {
        do {
            let question = ["version": item.version, "sheet": "\(sheet)", "short": "true"]
            let new: Sheet = try await raff.login.api.patient().get("files/\(item.id)/table", question, password: password)
            (table, chosen, trouble) = (new, mark.flatMap(new.cell), nil)
        } catch { if !isCancelled(error) { trouble = error } }
    }

    private func value(_ text: String) -> some View {
        ScrollView { Text(text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(16) }
            .frame(maxHeight: 120).fixedSize(horizontal: false, vertical: true).background(Look.panel)
    }

    private func sheets(_ names: [String]) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 4) {
                ForEach(names.indices, id: \.self) { index in
                    let isIt = index == sheet
                    Button(names[index]) { sheet = index }
                        .font(.subheadline.weight(isIt ? .semibold : .regular)).foregroundStyle(isIt ? Look.ink : Look.mute).lineLimit(1)
                        .padding(.horizontal, 14).frame(minHeight: 44).background(isIt ? Look.selected : .clear, in: .rect(cornerRadius: 10))
                        .accessibilityAddTraits(isIt ? .isSelected : [])
                }
            }
            .padding(.horizontal, 8)
        }
    }
}

extension Sheet {
    /// The names of the columns stand above them all the time, and not a second time as the first line.
    var first: Int { hasHead ? 1 : 0 }

    func value(_ at: TablePage.Cell) -> String {
        guard rows.indices.contains(at.row), rows[at.row].indices.contains(at.column) else { return "" }
        return rows[at.row][at.column]
    }

    func head(_ column: Int) -> String { hasHead ? value(.init(row: 0, column: column)) : lettersOf(column) }

    func cell(with mark: Mark) -> TablePage.Cell? {
        for (row, values) in rows.enumerated() {
            if let column = values.firstIndex(where: { value in mark.words.contains { !$0.isEmpty && value.localizedStandardContains($0) } }) {
                return .init(row: row, column: column)
            }
        }
        return nil
    }
}

/// 0 is "A", 25 is "Z", 26 is "AA", as in every table program.
nonisolated func lettersOf(_ column: Int) -> String {
    (column < 26 ? "" : lettersOf(column / 26 - 1)) + String(UnicodeScalar(UInt8(65 + column % 26)))
}

private struct Grid: UIViewRepresentable {
    let table: Sheet
    @Binding var chosen: TablePage.Cell?

    func makeUIView(context: Context) -> GridView { GridView(table, chosen) { chosen = $0 } }
    func updateUIView(_ view: GridView, context: Context) { view.show(table, chosen) }
}

/// It draws only what somebody can see, so a table with a thousand columns moves as quickly as a small one. The names of
/// the columns and the numbers of the rows stay where they are. Like every table program, it goes from left to right.
private final class GridView: UIScrollView {
    private var table: Sheet
    private var chosen: TablePage.Cell?
    private let choose: (TablePage.Cell) -> Void
    private let paper = Paper()
    /// Where each column begins, and where the last one ends.
    private var places: [CGFloat] = [0]
    private var side: CGFloat = 0
    private var high: CGFloat = 0
    private var laid: CGFloat = 0
    private var font = UIFont.preferredFont(forTextStyle: .footnote)

    init(_ table: Sheet, _ chosen: TablePage.Cell?, _ choose: @escaping (TablePage.Cell) -> Void) {
        (self.table, self.chosen, self.choose) = (table, chosen, choose)
        super.init(frame: .zero)
        paper.grid = self
        (paper.backgroundColor, paper.isUserInteractionEnabled, paper.contentMode) = (.clear, false, .redraw)
        (isDirectionalLockEnabled, contentInsetAdjustmentBehavior) = (true, .never)
        addSubview(paper)
        addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tap)))
        registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) { (view: GridView, _) in view.measure(); view.setNeedsLayout() }
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (view: GridView, _) in view.paper.setNeedsDisplay() }
    }

    required init?(coder: NSCoder) { nil }

    func show(_ new: Sheet, _ cell: TablePage.Cell?) {
        if new.sheet != table.sheet || new.rows.count != table.rows.count { (table, contentOffset) = (new, .zero); measure() }
        if cell != chosen { chosen = cell; paper.setNeedsDisplay() }
    }

    private func measure() {
        guard bounds.width > 0 else { return }
        font = .preferredFont(forTextStyle: .footnote)
        let large = max(1, font.pointSize / 13)
        // A long text never takes all the room.
        let most = max(128, bounds.width * 0.6)
        // A digit is wider than most letters, so nothing gets cut that would fit.
        let digit = "0".size(withAttributes: [.font: font]).width
        places = table.columns.reduce(into: [0]) { $0.append($0.last! + min(max(CGFloat($1.width) * digit + 20, 52 * large), most * large)) }
        (side, high) = (CGFloat("\(table.rows.count)".count * 8 + 16) * large, 36 * large)
        contentSize = CGSize(width: side + places.last!, height: high * CGFloat(table.rows.count - table.first + 1))
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if laid != bounds.width {
            let isFirst = laid == 0
            laid = bounds.width
            measure()
            // What a search found is chosen from the beginning.
            if isFirst, let chosen {
                let (x, y) = (places[chosen.column] - bounds.width / 4, CGFloat(chosen.row - table.first) * high - bounds.height / 3)
                contentOffset = CGPoint(x: min(max(0, x), max(0, contentSize.width - bounds.width)), y: min(max(0, y), max(0, contentSize.height - bounds.height)))
            }
        }
        paper.frame = bounds
        paper.setNeedsDisplay()
    }

    /// Of a line on the screen, 0 is the first one below the names.
    private var lines: Range<Int> {
        let count = table.rows.count - table.first
        guard high > 0 else { return 0..<0 }
        let from = min(max(0, Int(contentOffset.y / high)), count)
        return from..<max(from, min(count, Int(((contentOffset.y + bounds.height) / high).rounded(.up))))
    }

    private var columns: Range<Int> {
        let from = max(0, (places.firstIndex { $0 > contentOffset.x } ?? places.count) - 1)
        let to = places.firstIndex { $0 >= contentOffset.x + bounds.width - side } ?? places.count - 1
        return min(from, to)..<to
    }

    @objc private func tap(_ tap: UITapGestureRecognizer) {
        let at = tap.location(in: self)
        // The names and the numbers lie over the values.
        guard at.y - contentOffset.y > high, at.x - contentOffset.x > side else { return }
        let line = Int(at.y / high) - 1
        guard line < table.rows.count - table.first, let end = places.firstIndex(where: { $0 > at.x - side }), end > 0 else { return }
        choose(.init(row: line + table.first, column: end - 1))
    }

    fileprivate func draw() {
        let (x, y) = (contentOffset.x, contentOffset.y)
        let panel = UIColor(Look.panel), line = UIColor(Look.line)
        func write(_ text: String, _ box: CGRect, _ ink: Color, isBold: Bool = false, isRight: Bool = false) {
            let how = NSMutableParagraphStyle()
            (how.lineBreakMode, how.alignment) = (.byTruncatingTail, isRight ? .right : .left)
            let its = isBold ? UIFont.systemFont(ofSize: font.pointSize, weight: .semibold) : font
            let room = CGRect(x: box.minX + 8, y: box.midY - its.lineHeight / 2, width: box.width - 16, height: its.lineHeight)
            // One line is enough, also of a value with a whole page in it.
            let short = String(text.prefix(200)).replacing("\n", with: " ")
            short.draw(in: room, withAttributes: [.font: its, .foregroundColor: UIColor(ink), .paragraphStyle: how])
        }
        func edge(_ box: CGRect) {
            line.setFill()
            UIRectFill(CGRect(x: box.maxX - 0.5, y: box.minY, width: 0.5, height: box.height))
            UIRectFill(CGRect(x: box.minX, y: box.maxY - 0.5, width: box.width, height: 0.5))
        }
        func box(_ column: Int, _ top: CGFloat) -> CGRect { CGRect(x: side + places[column] - x, y: top, width: places[column + 1] - places[column], height: high) }
        for index in lines {
            let row = index + table.first
            for column in columns {
                let cell = TablePage.Cell(row: row, column: column), box = box(column, high * CGFloat(index + 1) - y)
                if cell == chosen { UIColor(Look.selected).setFill(); UIRectFill(box) }
                write(table.value(cell), box, Look.ink, isRight: table.columns[column].isNumber)
                edge(box)
            }
        }
        for index in lines {
            let box = CGRect(x: max(0, -x), y: high * CGFloat(index + 1) - y, width: side, height: high)
            panel.setFill()
            UIRectFill(box)
            write("\(index + table.first + 1)", box, Look.mute, isRight: true)
            edge(box)
        }
        let top = max(0, -y)
        panel.setFill()
        UIRectFill(CGRect(x: 0, y: top, width: bounds.width, height: high))
        for column in columns {
            let box = box(column, top)
            write(table.head(column), box, Look.ink, isBold: true, isRight: table.hasHead && table.columns[column].isNumber)
            edge(box)
        }
        let corner = CGRect(x: max(0, -x), y: top, width: side, height: high)
        panel.setFill()
        UIRectFill(corner)
        edge(corner)
    }

    /// Whoever listens to the screen hears one row after the other.
    override var accessibilityElements: [Any]? {
        get {
            lines.map { index in
                let one = UIAccessibilityElement(accessibilityContainer: self)
                let row = index + table.first
                one.accessibilityLabel = table.rows[row].indices.map { "\(table.head($0)): \(table.rows[row][$0])" }.joined(separator: ", ")
                one.accessibilityFrameInContainerSpace = CGRect(x: contentOffset.x, y: high * CGFloat(index + 1), width: bounds.width, height: high)
                return one
            }
        }
        set {}
    }

    private final class Paper: UIView {
        weak var grid: GridView?
        override func draw(_ rect: CGRect) { grid?.draw() }
    }
}
