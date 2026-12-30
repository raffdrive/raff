import Foundation

/// Brings a file here, and says how much of it arrived. After a break it goes on where it was.
func download(_ request: URLRequest, _ tell: @escaping @MainActor @Sendable (Double) -> Void) async throws -> URL {
    var resume: Data?
    var tries = 0
    while true {
        let listener = Listener(tell)
        do {
            let (file, answer) = if let resume {
                try await Api.session.download(resumeFrom: resume, delegate: listener)
            } else {
                try await Api.session.download(for: request, delegate: listener)
            }
            if (answer as? HTTPURLResponse).map({ !(200..<300).contains($0.statusCode) }) ?? true {
                _ = try Api.check(answer, (try? Data(contentsOf: file)) ?? Data())
            }
            return file
        } catch let error as URLError where error.code != .cancelled && error.code != .notConnectedToInternet {
            resume = error.downloadTaskResumeData
            // As long as something arrives, it is only a bad connection.
            tries = resume == nil ? tries + 1 : 0
            if tries > 2 { throw error }
            try await Task.sleep(for: .seconds(1))
        }
    }
}

/// Hears how much of something arrived, or left.
nonisolated final class Listener: NSObject, URLSessionTaskDelegate {
    private let tell: @MainActor @Sendable (Double) -> Void
    init(_ tell: @escaping @MainActor @Sendable (Double) -> Void) { self.tell = tell }

    func urlSession(_ session: URLSession, didCreateTask task: URLSessionTask) {
        let watch = task.progress.observe(\.fractionCompleted) { [tell] progress, _ in
            let part = progress.fractionCompleted
            Task { @MainActor in tell(part) }
        }
        objc_setAssociatedObject(task, &key, watch, .OBJC_ASSOCIATION_RETAIN)
    }
}

private nonisolated(unsafe) var key = 0
