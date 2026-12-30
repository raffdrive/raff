@preconcurrency import FileProvider
import Foundation

/// Small pictures of what is in the files. The server makes them, so no file has to come for it.
extension FilesApp: NSFileProviderThumbnailing {
    func fetchThumbnails(
        for ids: [NSFileProviderItemIdentifier], requestedSize: CGSize,
        perThumbnailCompletionHandler: @escaping (NSFileProviderItemIdentifier, Data?, (any Error)?) -> Void, completionHandler: @escaping ((any Error)?) -> Void
    ) -> Foundation.Progress {
        let tell = Lent(perThumbnailCompletionHandler)
        return answer {
            try Self.mayRead()
            let api = try Self.api()
            try await withThrowingTaskGroup(of: (NSFileProviderItemIdentifier, Result<Data?, any Error>).self) { group in
                var rest = ids[...]
                func next() {
                    guard let id = rest.popFirst() else { return }
                    group.addTask {
                        do {
                            let it: Found = try await api.get("items/\(id.rawValue)")
                            guard it.hasSmall || it.hasLarge else { return (id, .success(nil)) }
                            let what = ["version": it.version, "large": "\(it.hasLarge && max(requestedSize.width, requestedSize.height) > 400)"]
                            return (id, .success(try await api.send(api.request(api.at("files/\(id.rawValue)/picture", what))).0))
                        } catch let trouble as Trouble where trouble.isFinal { return (id, .success(nil)) // It shows the icon of its kind.
                        } catch { return (id, .failure(forApple(error))) }
                    }
                }
                for _ in 0..<4 { next() }
                for try await (id, picture) in group {
                    do { tell.it(id, try picture.get(), nil) } catch { tell.it(id, nil, error) }
                    next()
                }
            }
        } then: { (_: Void?, error) in completionHandler(error) }
    }
}
