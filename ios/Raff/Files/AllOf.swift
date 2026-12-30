@preconcurrency import FileProvider

/// Reads a list of the Files app to its end.
nonisolated final class AllOf: NSObject, NSFileProviderEnumerationObserver, @unchecked Sendable {
    private var all: [any NSFileProviderItemProtocol] = []
    private let list: any NSFileProviderEnumerator
    private let done: AsyncStream<Void>.Continuation

    static func items(_ list: any NSFileProviderEnumerator) async -> [any NSFileProviderItemProtocol] {
        let (end, done) = AsyncStream.makeStream(of: Void.self)
        let here = AllOf(list, done)
        list.enumerateItems(for: here, startingAt: NSFileProviderPage.initialPageSortedByName as NSFileProviderPage)
        // iOS can forget us in the middle.
        let limit = Task {
            try await Task.sleep(for: .seconds(20))
            done.finish()
        }
        for await _ in end {}
        limit.cancel()
        return here.all
    }

    private init(_ list: any NSFileProviderEnumerator, _ done: AsyncStream<Void>.Continuation) { (self.list, self.done) = (list, done) }

    func didEnumerate(_ some: [any NSFileProviderItemProtocol]) { all += some }
    func finishEnumerating(upTo next: NSFileProviderPage?) { if let next { list.enumerateItems(for: self, startingAt: next) } else { done.finish() } }
    func finishEnumeratingWithError(_ error: any Error) { done.finish() }
}
