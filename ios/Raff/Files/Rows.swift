import NukeUI
import SwiftUI

/// A line of a list of files.
struct FileRow: View {
    let line: Line
    var list: Lists?
    /// What is written in it around the words of a search. Every second piece is one of them.
    var around: [String]?
    let open: () -> Void
    @Environment(\.editMode) private var editing

    var body: some View {
        // The menu stands beside the button and not in it, or a press on it would open the file too.
        HStack(spacing: 14) {
            Button(action: open) {
                HStack(spacing: 14) {
                    Picture(item: line.item)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(line.item.name).foregroundStyle(Look.ink).oneLine()
                        Second(line: line, list: list)
                        if let around { Around(pieces: around) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            if editing?.wrappedValue.isEditing != true { FileMenuButton(items: [line.item]) }
        }
    }
}

/// What is said about a file below its name.
struct Second: View {
    let line: Line
    var list: Lists?
    var isShort = false
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(spacing: 8) {
            Text(about).lineLimit(size.isAccessibilitySize ? 3 : 1).layoutPriority(-1)
            Marks(line: line, isShort: isShort)
        }
        .font(.footnote).foregroundStyle(Look.mute)
    }

    private var about: String {
        let item = line.item
        let when = list == .recent ? line.listed?.openedAt ?? item.changedAt : item.changedAt
        var all: [String] = []
        if list == .shared, let who = line.listed?.sharedBy { all.append(t("from_name", who)) }
        if list != nil, list != .shared {
            if let folder = line.listed?.folderName { all.append(folder.isEmpty ? t("my_files") : folder) }
        }
        all.append(Words.short(when))
        if !item.isFolder && !(isShort && all.count > 1) { all.append(Words.size(item.bytes)) }
        return Words.line(all)
    }
}

/// What is special about a file, if anything.
struct Marks: View {
    let line: Line
    var isShort = false

    var body: some View {
        let item = line.item
        if item.scan == .infected {
            mark(Icon.virus, t("state_virus"), text: t("state_virus")).foregroundStyle(Look.danger)
        } else if !item.isFolder, item.scan == nil, raff.login.account?.scansFiles == true {
            mark(Icon.checking, t("state_checking"), text: isShort ? nil : t("state_checking"))
        } else if item.scan == .not_scannable {
            mark(Icon.notChecked, t("state_not_checked"), text: isShort ? nil : t("state_not_checked"))
        }
        if let tags = raff.files.names(of: item).nonEmpty {
            mark(Icon.tag, tags.joined(separator: ", "), text: isShort ? nil : tags[0] + (tags.count > 1 ? " +\(tags.count - 1)" : ""))
        }
        if line.listed?.list == Lists.links.rawValue, let link = line.listed {
            if link.opened > 0 { mark(Icon.look, t("link_opened"), text: Words.number(link.opened)) }
            if link.hasPassword { mark(Icon.password, t("password")) }
            if let end = link.expiresAt {
                if end < .now {
                    mark(Icon.expired, t("link_expired"), text: t("link_expired")).foregroundStyle(Look.danger)
                } else {
                    mark(Icon.expires, t("link_until", Words.short(end)))
                }
            }
        }
        if raff.copies.isKept(item) { mark(Icon.kept, t("kept")) }
        if item.isStarred { mark("star.fill", t("state_starred")).foregroundStyle(Look.number) }
        if item.hasLink { mark(Icon.link, t("state_public")) }
        if item.sharedWith > 0 {
            mark(Icon.shared, t("state_shared", item.sharedWith), text: Words.number(item.sharedWith))
        }
    }

    private func mark(_ icon: String, _ says: String, text: String? = nil) -> some View {
        HStack(spacing: 3) {
            Image(systemName: icon).imageScale(.small)
            if let text { Text(text).lineLimit(1) }
        }
        .accessibilityElement().accessibilityLabel(says)
    }
}

extension Array {
    var nonEmpty: Self? { isEmpty ? nil : self }
}

extension Files {
    func names(of item: Entry) -> [String] {
        item.tags.isEmpty ? [] : (tags ?? []).filter { item.tagIds.contains($0.id) }.map(\.name)
    }
}

private struct Around: View {
    let pieces: [String]
    var body: some View {
        let text = pieces.enumerated().reduce(Text(verbatim: "")) { all, one in
            let (index, piece) = one
            let next = index % 2 == 0 ? Text(verbatim: piece) : Text(verbatim: piece).bold().foregroundStyle(Look.ink)
            return Text("\(all)\(next)")
        }
        text.font(.footnote).foregroundStyle(Look.mute).lineLimit(2)
    }
}

/// Folders are small cards that are all alike, files show what is in them.
struct FileTile: View {
    let line: Line
    var list: Lists?
    let isPicked: Bool
    let open: () -> Void

    var body: some View {
        Button(action: open) { tile }.buttonStyle(.plain).accessibilityAddTraits(isPicked ? .isSelected : [])
            .overlay(alignment: .bottomTrailing) { FileMenuButton(items: [line.item]).padding(.trailing, 4).padding(.bottom, 11) }
    }

    private var tile: some View {
        let item = line.item
        return VStack(spacing: 0) {
            if !item.isFolder {
                Preview(item: item).frame(height: 118).frame(maxWidth: .infinity).clipShape(.rect(cornerRadius: 10))
                    .overlay { RoundedRectangle(cornerRadius: 10).stroke(Look.line) }
            }
            HStack(spacing: 8) {
                if item.isFolder || item.hasSmall { FileIcon(item, size: item.isFolder ? 32 : 26) }
                VStack(alignment: .leading, spacing: 1) {
                    Text(item.name).font(.subheadline).foregroundStyle(Look.ink).oneLine()
                    Second(line: line, list: list, isShort: true)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            // The menu lies on top of this.
            .padding(.trailing, 44).frame(minHeight: 54)
        }
        .padding(4).background(isPicked ? Look.selected : .clear, in: .rect(cornerRadius: 12)).contentShape(.rect)
        .overlay(alignment: .topTrailing) {
            if isPicked { Image(systemName: "checkmark.circle.fill").font(.title3).foregroundStyle(Look.accent).padding(10) }
        }
    }

    private struct Preview: View {
        let item: Entry
        var body: some View {
            ZStack {
                Look.panel
                if let request = picture(of: item) {
                    LazyImage(request: request) { state in
                        if let image = state.image {
                            image.resizable().scaledToFill().background(.white)
                        } else if state.error != nil {
                            FileIcon(item, size: 56)
                        }
                    }
                    // The title of a page is at its top.
                    .frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity, alignment: item.isPage ? .top : .center)
                } else {
                    FileIcon(item, size: 56)
                }
            }
            .accessibilityHidden(true)
        }
    }
}

private let widths = [0.56, 0.72, 0.44, 0.64, 0.8, 0.5, 0.68, 0.6, 0.76, 0.52]

/// Rows that are still on their way.
struct RowBones: View {
    var count = 10
    var body: some View {
        Bones {
            VStack(spacing: 0) {
                ForEach(0..<count, id: \.self) { index in
                    HStack(spacing: 14) {
                        Bone(width: 42, height: 42)
                        GeometryReader { room in
                            VStack(alignment: .leading, spacing: 9) {
                                Bone(width: room.size.width * widths[index % widths.count])
                                Bone(width: 96, height: 9)
                            }
                            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                        }
                    }
                    .frame(height: 62).padding(.horizontal, 16)
                }
            }
        }
    }
}

struct TileBones: View {
    var body: some View {
        Bones {
            LazyVGrid(columns: tileColumns, spacing: 8) {
                // Most folders begin with folders.
                ForEach(0..<8, id: \.self) { index in
                    HStack(spacing: 8) {
                        Bone(width: 32, height: 32)
                        VStack(alignment: .leading, spacing: 8) {
                            Bone(width: 110 * widths[index % widths.count] + 16)
                            Bone(width: 56, height: 9)
                        }
                        Spacer()
                    }
                    .frame(height: 54).padding(4)
                }
            }
            .padding(.horizontal, 12)
        }
    }
}

var tileColumns: [GridItem] {
    // With very large letters only one fits beside another menu.
    UIApplication.shared.preferredContentSizeCategory.isAccessibilityCategory
        ? [GridItem(.flexible())] : [GridItem(.adaptive(minimum: isPad ? 200 : 160, maximum: 260), spacing: 8)]
}
