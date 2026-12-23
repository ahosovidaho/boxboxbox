import SwiftUI
import UIKit

/// Where the data comes from: the server on the Mac, or the same server inside this app.
enum DataSource {
    static let localPort: UInt16 = 18099
    static let localAddress = "127.0.0.1:18099"

    static func address(standalone: Bool, server: String) -> String {
        standalone ? localAddress : server
    }
}

/// The BOXBOXBOX server in the app (Rust, `boxbox_start`/`boxbox_stop`). iOS suspends an app in
/// the background and takes its sockets, so the server is stopped shortly after leaving the app
/// and started again on return; the data is on disk and a recording under way continues.
@MainActor
final class LocalServer: ObservableObject {
    enum State: Equatable {
        case stopped
        case starting
        case running
        case failed(String)
    }

    @Published private(set) var state: State = .stopped

    /// Start and stop block, and never overlap
    private let queue = DispatchQueue(label: "cz.tamayo.boxboxbox.server", qos: .userInitiated)
    /// Stay up this long in the background (iOS allows about 30 s)
    private static let grace: TimeInterval = 15
    private var background: UIBackgroundTaskIdentifier = .invalid
    private var pendingStop: DispatchWorkItem?
    /// Bumped by every start/stop: the result of an older start is ignored
    private var generation = 0

    func start() {
        cancelStop()
        if state == .running || state == .starting { return }
        state = .starting
        generation += 1
        let gen = generation
        queue.async {
            let error = Self.launch()
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    guard gen == self.generation else { return }
                    self.state = error.map { State.failed($0) } ?? .running
                }
            }
        }
    }

    func stop() {
        cancelStop()
        guard state != .stopped else { return }
        halt {}
    }

    /// The app went to the background: a short look elsewhere does not interrupt anything.
    func stopSoon() {
        guard state == .running || state == .starting, pendingStop == nil else { return }
        background = UIApplication.shared.beginBackgroundTask(withName: "server") { [weak self] in
            // Out of time: iOS wants an answer now
            MainActor.assumeIsolated { self?.finishInBackground() }
        }
        let item = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated { self?.finishInBackground() }
        }
        pendingStop = item
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.grace, execute: item)
    }

    private func finishInBackground() {
        pendingStop?.cancel()
        pendingStop = nil
        let task = background
        background = .invalid
        halt { if task != .invalid { UIApplication.shared.endBackgroundTask(task) } }
    }

    private func cancelStop() {
        pendingStop?.cancel()
        pendingStop = nil
        if background != .invalid {
            UIApplication.shared.endBackgroundTask(background)
            background = .invalid
        }
    }

    private func halt(_ done: @escaping @MainActor () -> Void) {
        generation += 1
        state = .stopped
        queue.async {
            boxbox_stop()
            DispatchQueue.main.async { MainActor.assumeIsolated { done() } }
        }
    }

    /// Runs on `queue`. Returns the error text, or nil when the server is running.
    private nonisolated static func launch() -> String? {
        let fm = FileManager.default
        // Documents: visible in Files (On My iPhone → BOXBOXBOX), so data can be copied in and out
        guard let dir = fm.urls(for: .documentDirectory, in: .userDomainMask).first else { return "Chybí složka dokumentů" }
        var recordings = dir.appendingPathComponent("recordings", isDirectory: true)
        try? fm.createDirectory(at: recordings, withIntermediateDirectories: true)
        // Recorded laps are large: not into the iCloud backup
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? recordings.setResourceValues(values)

        guard let error = boxbox_start(dir.path, DataSource.localPort, posixZone()) else { return nil }
        defer { boxbox_free(error) }
        return String(cString: error)
    }

    /// "LOC-1" for UTC+1 (POSIX counts west of Greenwich as positive)
    private nonisolated static func posixZone() -> String {
        let s = TimeZone.current.secondsFromGMT(), a = abs(s)
        let minutes = a / 60 % 60
        return "LOC" + (s > 0 ? "-" : "+") + "\(a / 3600)" + (minutes > 0 ? String(format: ":%02d", minutes) : "")
    }
}
