import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// The yellow button: everything that can come into a folder.
struct AddButton: View {
    let folder: String
    @State private var isPicking: UTType?
    @State private var showsPhotos = false
    @State private var showsCamera = false
    @State private var isNaming = false
    @State private var name = ""
    @State private var photos: [PhotosPickerItem] = []

    var body: some View {
        Menu {
            Button(t("new_folder"), systemImage: Icon.newFolder) { (name, isNaming) = ("", true) }
            if UIImagePickerController.isSourceTypeAvailable(.camera) {
                Button(t("add_camera"), systemImage: Icon.camera) { showsCamera = true }
            }
            Button(t("add_folder"), systemImage: Icon.uploadFolder) { isPicking = .folder }
            Button(t("add_files"), systemImage: Icon.upload) { isPicking = .item }
            Button(t("add_photos"), systemImage: Icon.photos) { showsPhotos = true }
        } label: {
            Image(systemName: Icon.add).font(.title2.weight(.semibold)).foregroundStyle(Look.goldInk).frame(width: 58, height: 58)
                .modifier(Gold())
        }
        .accessibilityLabel(t("add_menu")).padding(16)
        .naming(t("new_folder"), isOn: $isNaming, text: $name, yes: t("create")) { raff.actions.addFolder(name, in: folder) }
        .photosPicker(isPresented: $showsPhotos, selection: $photos, preferredItemEncoding: .current)
        .onChange(of: photos) { takePhotos() }
        .fileImporter(
            isPresented: Binding { isPicking != nil } set: { if !$0 { isPicking = nil } },
            allowedContentTypes: [isPicking ?? .item], allowsMultipleSelection: true
        ) {
            switch $0 {
            case .success(let urls): raff.uploads.add(urls, to: folder)
            case .failure(let error): raff.notices.tell(error.localizedDescription)
            }
        }
        .fullScreenCover(isPresented: $showsCamera) {
            Camera { if let url = $0 { raff.uploads.add(photos: 1, to: folder) { _ in url } }; showsCamera = false }.ignoresSafeArea()
        }
    }

    private func takePhotos() {
        guard !photos.isEmpty else { return }
        let some = photos
        photos = []
        raff.uploads.add(photos: some.count, to: folder) { index in
            guard let file = try await some[index].loadTransferable(type: Taken.self) else { throw Trouble.unreadable }
            return file.url
        }
    }
}

/// The new iPhones have glass, the older ones a button like always.
private struct Gold: ViewModifier {
    func body(content: Content) -> some View {
        #if compiler(>=6.2) && !targetEnvironment(macCatalyst)
        if #available(iOS 26, *) {
            content.glassEffect(.regular.tint(Look.gold).interactive(), in: .circle)
        } else { old(content) }
        #else
        old(content)
        #endif
    }
    private func old(_ content: Content) -> some View {
        content.background(Look.gold, in: .circle).shadow(color: .black.opacity(0.22), radius: 7, y: 3)
    }
}

/// A photo as it lies on the iPhone, with its name.
private nonisolated struct Taken: Transferable {
    let url: URL
    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .item) { file in
            // What iOS gives us is gone right after this.
            let copy = try ownFolder().appending(path: file.file.lastPathComponent)
            try FileManager.default.copyItem(at: file.file, to: copy)
            return Taken(url: copy)
        }
    }
}

private nonisolated func ownFolder() throws -> URL {
    let folder = URL.temporaryDirectory.appending(path: UUID().uuidString)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder
}

/// The camera of iOS itself.
private struct Camera: UIViewControllerRepresentable {
    let onDone: (URL?) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(onDone) }

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let camera = UIImagePickerController()
        camera.sourceType = .camera
        camera.mediaTypes = [UTType.image.identifier, UTType.movie.identifier]
        camera.videoQuality = .typeHigh
        camera.delegate = context.coordinator
        return camera
    }

    func updateUIViewController(_ camera: UIImagePickerController, context: Context) {}

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        private let onDone: (URL?) -> Void
        init(_ onDone: @escaping (URL?) -> Void) { self.onDone = onDone }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) { onDone(nil) }

        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            let day = Date.now.formatted(.verbatim("\(year: .defaultDigits)-\(month: .twoDigits)-\(day: .twoDigits) \(hour: .twoDigits(clock: .twentyFourHour, hourCycle: .zeroBased)).\(minute: .twoDigits).\(second: .twoDigits)", timeZone: .current, calendar: .current))
            do {
                if let film = info[.mediaURL] as? URL {
                    let url = try ownFolder().appending(path: "\(day).\(film.pathExtension)")
                    try FileManager.default.moveItem(at: film, to: url)
                    onDone(url)
                } else if let photo = info[.originalImage] as? UIImage, let bytes = photo.jpegData(compressionQuality: 0.92) {
                    let url = try ownFolder().appending(path: "\(day).jpg")
                    try bytes.write(to: url)
                    onDone(url)
                } else { throw Trouble.unreadable }
            } catch {
                raff.notices.tell(isFull(error) ? explain(Trouble.full) : error.localizedDescription)
                onDone(nil)
            }
        }
    }
}
