import Nuke
import SwiftUI

/// What stays of a picture: the places of its four edges, from 0 to 1. The same as `crop.ts` on the website.
nonisolated struct Part: Equatable {
    var left = 0.0, top = 0.0, right = 1.0, bottom = 1.0
    /// Smaller than this, nobody can hold it any more.
    private static let least = 0.04
    var width: Double { right - left }
    var height: Double { bottom - top }
    var isAll: Bool { self == Part() }

    /// What a finger holds. -1 is left or top, 1 is right or bottom, and 0 for both is all of it.
    struct Handle: Equatable { var across = 0, down = 0 }

    /// A handle moves so far. It never leaves the picture, and the edges never pass each other.
    func pulled(_ handle: Handle, _ x: Double, _ y: Double) -> Part {
        if handle == Handle() {
            let across = min(max(x, -left), 1 - right), down = min(max(y, -top), 1 - bottom)
            return Part(left: left + across, top: top + down, right: right + across, bottom: bottom + down)
        }
        var new = self
        if handle.across < 0 { new.left = min(max(left + x, 0), right - Self.least) }
        if handle.across > 0 { new.right = max(min(right + x, 1), left + Self.least) }
        if handle.down < 0 { new.top = min(max(top + y, 0), bottom - Self.least) }
        if handle.down > 0 { new.bottom = max(min(bottom + y, 1), top + Self.least) }
        return new
    }

    /// The same part, after the picture was turned a quarter to the right.
    var turned: Part { Part(left: 1 - bottom, top: left, right: 1 - top, bottom: right) }

    /// The same part, after left and right changed places.
    var mirrored: Part { Part(left: 1 - right, top: top, right: 1 - left, bottom: bottom) }

    /// The nearest handle that a finger can mean.
    func handle(at finger: CGPoint, in size: CGSize) -> Handle {
        // Of a small part, the corners would cover all of it, and nobody could move it.
        func near(_ at: Double, _ from: Double, _ to: Double) -> Int {
            let reach = min(32, (to - from) / 3)
            return abs(at - from) < reach ? -1 : abs(at - to) < reach ? 1 : 0
        }
        return Handle(across: near(finger.x, left * size.width, right * size.width), down: near(finger.y, top * size.height, bottom * size.height))
    }
}

/// What somebody wants to change. The same order as on the server: mirrored, turned, cut, and then smaller.
nonisolated struct PhotoChanges: Equatable {
    private(set) var isMirrored = false
    private(set) var turns = 0
    var part = Part()
    var scale = 1.0

    var isSideways: Bool { turns % 2 == 1 }
    var isAny: Bool { isMirrored || turns > 0 || !part.isAll || scale < 1 }

    mutating func turn(_ quarters: Int) {
        turns = (turns + quarters) % 4
        for _ in 0..<quarters { part = part.turned }
    }

    mutating func mirror() {
        // What was turned to the right before is turned to the left in a mirror.
        (isMirrored, turns, part) = (!isMirrored, (4 - turns) % 4, part.mirrored)
    }

    /// What is left of a picture with so many pixels.
    func left(of full: CGSize, _ scale: Double) -> CGSize {
        let (width, height) = isSideways ? (full.height, full.width) : (full.width, full.height)
        return CGSize(width: max(1, (width * part.width * scale).rounded()), height: max(1, (height * part.height * scale).rounded()))
    }

    func edit(_ version: String, _ full: CGSize?) -> Edit {
        let crop = part.isAll ? nil : Crop(height: part.height, left: part.left, top: part.top, width: part.width)
        let width = scale < 1 ? full.map { Int(left(of: $0, scale).width) } : nil
        return Edit(crop: crop, isMirrored: isMirrored, turns: turns, version: version, width: width)
    }
}

extension Entry {
    /// The server can change it, and this person may.
    var isEditable: Bool {
        let editable: Set = ["", "jpg", "jpeg", "png", "webp", "avif", "bmp", "heic", "heif", "tif", "tiff"]
        return what == .picture && editable.contains(endingOf(name)) && version != nil && scan != .infected && level.may(.edit)
    }
}

/// Turns, mirrors, cuts and shrinks a picture. The server does it with the original, and keeps the old version.
struct EditPhoto: View {
    let item: Entry
    /// Gets the ID of what it became.
    let onSaved: (String) -> Void
    @State private var changes = PhotoChanges()
    @State private var image: UIImage?
    /// How big it really is, as soon as somebody knows.
    @State private var full: CGSize?
    @State private var held: (handle: Part.Handle, from: Part)?
    @State private var isSaving = false
    @Environment(\.dismiss) private var close

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                GeometryReader { room in stage(room.size).frame(maxWidth: .infinity, maxHeight: .infinity) }.padding(.horizontal, 28).padding(.vertical, 20)
                if isSaving { Mosaic(done: 1).modifier(Breathing()).padding(.horizontal, 28).padding(.bottom, 12) }
            }
            .background(Look.night)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(t("cancel")) { leave() } }
                ToolbarItem(placement: .confirmationAction) { Button(t("save"), action: save).disabled(!changes.isAny || isSaving) }
                ToolbarItemGroup(placement: .bottomBar) {
                    Button(t("rotate_left"), systemImage: "rotate.left") { changes.turn(3) }.disabled(isSaving)
                    Spacer()
                    Button(t("rotate_right"), systemImage: "rotate.right") { changes.turn(1) }.disabled(isSaving)
                    Spacer()
                    Button(t("mirror"), systemImage: "arrow.left.and.right.righttriangle.left.righttriangle.right") { changes.mirror() }.disabled(isSaving)
                    Spacer()
                    if let full { sizes(full).disabled(isSaving) }
                }
            }
        }
        .noticed().tint(Look.accent).preferredColorScheme(.dark).interactiveDismissDisabled()
        .task {
            if let small = picture(of: item) { image = ImagePipeline.shared.cache[small]?.image }
            do { image = try await sharp(item) } catch { if image == nil, !isCancelled(error) { raff.notices.tell(explain(error)) } }
        }
        .task { if let file = try? await raff.copies.get(item) { full = sizeOf(file) } }
    }

    @ViewBuilder private func stage(_ room: CGSize) -> some View {
        if let image, image.size.height > 0 {
            let ratio = changes.isSideways ? image.size.height / image.size.width : image.size.width / image.size.height
            let wide = min(room.width, room.height * ratio), high = wide / ratio
            Image(uiImage: image).resizable()
                .frame(width: changes.isSideways ? high : wide, height: changes.isSideways ? wide : high)
                .scaleEffect(x: changes.isMirrored ? -1 : 1).rotationEffect(.degrees(Double(changes.turns) * 90))
                // White, as everywhere behind pictures.
                .frame(width: wide, height: high).background(.white)
                .overlay { Frame(part: changes.part) }
                // Fingers may also begin a little outside.
                .contentShape(Rectangle().inset(by: -24)).gesture(pull(CGSize(width: wide, height: high)))
                .opacity(isSaving ? 0.45 : 1).accessibilityElement().accessibilityLabel(item.name).accessibilityAddTraits(.isImage)
        } else {
            Bone(height: room.height * 0.6).modifier(Breathing())
        }
    }

    private func pull(_ size: CGSize) -> some Gesture {
        DragGesture(minimumDistance: 0).onChanged { move in
            if isSaving { return }
            let now = held ?? (changes.part.handle(at: move.startLocation, in: size), changes.part)
            held = now
            changes.part = now.from.pulled(now.handle, move.translation.width / size.width, move.translation.height / size.height)
        }.onEnded { _ in held = nil }
    }

    /// On a phone, nobody wants to type how many pixels.
    private func sizes(_ full: CGSize) -> some View {
        func size(_ scale: Double) -> String {
            let left = changes.left(of: full, scale)
            return "\(Int(left.width)) × \(Int(left.height))"
        }
        return Menu(size(changes.scale)) {
            Picker(t("edit_size"), selection: $changes.scale) { ForEach([1, 0.5, 0.25, 0.125], id: \.self) { Text(size($0)).tag($0) } }
        }
        .font(.subheadline.monospacedDigit()).accessibilityLabel("\(t("edit_size")): \(size(changes.scale))")
    }

    private func leave() {
        close()
        if isSaving { raff.notices.tell(t("edit_saving")) }
    }

    private func save() {
        guard let version = item.version else { return }
        isSaving = true
        // It is saved also if somebody leaves meanwhile.
        Task {
            let became = await raff.actions.edit(item, changes.edit(version, full))
            isSaving = false
            if let became { onSaved(became) }
        }
    }

    /// Only the file itself says how big it really is, and which way is up in it.
    private func sizeOf(_ file: URL) -> CGSize? {
        guard let source = CGImageSourceCreateWithURL(file as CFURL, nil),
            let about = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
            let width = about[kCGImagePropertyPixelWidth] as? Double, let height = about[kCGImagePropertyPixelHeight] as? Double
        else { return nil }
        let isOnItsSide = (about[kCGImagePropertyOrientation] as? Int ?? 1) >= 5
        return isOnItsSide ? CGSize(width: height, height: width) : CGSize(width: width, height: height)
    }
}

/// What goes away is dark.
private struct Frame: View {
    let part: Part
    var body: some View {
        // iOS also draws on other threads.
        Canvas { @Sendable [part, night = Look.night] canvas, size in
            let box = CGRect(x: part.left * size.width, y: part.top * size.height, width: part.width * size.width, height: part.height * size.height)
            var away = Path(CGRect(origin: .zero, size: size))
            away.addRect(box)
            canvas.fill(away, with: .color(night.opacity(0.65)), style: FillStyle(eoFill: true))
            var thirds = Path()
            for third in [1.0, 2.0] {
                let (x, y) = (box.minX + box.width * third / 3, box.minY + box.height * third / 3)
                thirds.move(to: CGPoint(x: x, y: box.minY)); thirds.addLine(to: CGPoint(x: x, y: box.maxY))
                thirds.move(to: CGPoint(x: box.minX, y: y)); thirds.addLine(to: CGPoint(x: box.maxX, y: y))
            }
            canvas.stroke(thirds, with: .color(.white.opacity(0.35)))
            canvas.stroke(Path(box), with: .color(.white), lineWidth: 2)
        }
        .overlay {
            // Half of a corner lies outside of the picture.
            GeometryReader { room in
                ForEach(0..<4, id: \.self) { index in
                    let x = index % 2 == 0 ? part.left : part.right, y = index < 2 ? part.top : part.bottom
                    Circle().fill(.white).frame(width: 18, height: 18).position(x: x * room.size.width, y: y * room.size.height)
                }
            }
        }
        .environment(\.layoutDirection, .leftToRight).allowsHitTesting(false)
    }
}
