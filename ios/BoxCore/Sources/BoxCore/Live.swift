import Foundation
#if canImport(Combine)
import Combine
#else
// Linux (tests of the logic without a Mac): the same names without the effect
import FoundationNetworking
public protocol ObservableObject: AnyObject {}
@propertyWrapper public struct Published<Value> {
    public var wrappedValue: Value
    public init(wrappedValue: Value) { self.wrappedValue = wrappedValue }
}
#endif

/// The live data of the server (`/ws`): connects, reconnects after a loss, decodes off the main
/// thread and publishes at most `maxRate` snapshots a second (the server sends up to 30).
@MainActor
public final class LiveConnection: ObservableObject {
    public enum Status: Equatable {
        case idle
        case connecting
        case connected
        case demo
        case failed(String)
    }

    @Published public private(set) var snapshot: Snapshot?
    @Published public private(set) var status: Status = .idle
    @Published public private(set) var server: ServerVersion?
    /// The server speaks a newer API than this app knows
    @Published public private(set) var outdated = false
    public private(set) var api: BoxAPI?

    public var maxRate: Double = 15
    private var task: URLSessionWebSocketTask?
    private let session = URLSession(configuration: .default)
    /// Bumped on every connect/disconnect: callbacks of an older connection are ignored
    private var generation = 0
    private var lastPublish = Date.distantPast
    private var demoTask: Task<Void, Never>?
    private var watchdog: Task<Void, Never>?
    private var lastMessage = Date.distantPast
    /// The server writes at least once a second, also without GT7: this long without a word and
    /// the connection is dead (Wi-Fi lost), even when the socket does not know yet
    private static let silence: TimeInterval = 6

    public init() {}

    public func connect(to address: String) {
        let base = BoxAPI.base(from: address)
        // Another source: nothing of the old one may stay on the screen
        if base == nil || base != api?.base || status == .demo { forget() }
        stop()
        guard let base else {
            api = nil
            status = .failed("chybí adresa, zadej ji v Nastavení")
            return
        }
        api = BoxAPI(base: base)
        start(generation)
    }

    /// Cycles through the sample race (no server needed)
    public func startDemo() {
        forget()
        stop()
        api = nil
        status = .demo
        let gen = generation
        demoTask = Task { [weak self] in
            var i = 0
            while !Task.isCancelled {
                guard let self, gen == self.generation else { return }
                self.snapshot = Samples.snapshot(Samples.names[i % Samples.names.count])
                i += 1
                try? await Task.sleep(nanoseconds: 3_000_000_000)
            }
        }
    }

    /// Drops what is on the screen (another source of data)
    public func forget() {
        snapshot = nil
        server = nil
        outdated = false
    }

    public func stop() {
        generation += 1
        watchdog?.cancel()
        watchdog = nil
        task?.cancel(with: .goingAway, reason: nil)
        task = nil
        demoTask?.cancel()
        demoTask = nil
        status = .idle
    }

    private func start(_ gen: Int) {
        guard gen == generation, let url = api?.socket else { return }
        if case .failed = status {} else { status = .connecting } // no flicker while retrying
        lastMessage = Date()
        let t = session.webSocketTask(with: url)
        task = t
        t.resume()
        receive(t, gen)
        watch(gen)
        if let api {
            Task { [weak self] in
                let v = try? await api.serverVersion()
                guard let self, gen == self.generation else { return }
                self.server = v
                self.outdated = (v?.api ?? BoxAPI.version) > BoxAPI.version
            }
        }
    }

    private func watch(_ gen: Int) {
        watchdog?.cancel()
        watchdog = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard let self, !Task.isCancelled, gen == self.generation else { return }
                if Date().timeIntervalSince(self.lastMessage) > Self.silence {
                    self.retry("Server neodpovídá")
                    return
                }
            }
        }
    }

    /// Drops the connection and tries again in a moment.
    private func retry(_ why: String) {
        generation += 1
        let gen = generation
        watchdog?.cancel()
        task?.cancel(with: .goingAway, reason: nil)
        task = nil
        status = .failed(why)
        Task { [weak self] in
            try? await Task.sleep(nanoseconds: 2_000_000_000)
            self?.start(gen)
        }
    }

    private nonisolated func receive(_ t: URLSessionWebSocketTask, _ gen: Int) {
        t.receive { [weak self] result in
            switch result {
            case .success(let message):
                var data: Data?
                switch message {
                case .string(let s): data = s.data(using: .utf8)
                case .data(let d): data = d
                @unknown default: data = nil
                }
                let snap = data.flatMap { try? JSONDecoder.box.decode(Snapshot.self, from: $0) }
                Task { @MainActor [weak self] in
                    guard let self, gen == self.generation else { return }
                    if self.status != .connected { self.status = .connected }
                    let now = Date()
                    self.lastMessage = now
                    if let snap, now.timeIntervalSince(self.lastPublish) >= 1 / self.maxRate {
                        self.lastPublish = now
                        self.snapshot = snap
                    }
                }
                self?.receive(t, gen)
            case .failure(let error):
                Task { @MainActor [weak self] in
                    guard let self, gen == self.generation else { return }
                    self.retry(error.localizedDescription)
                }
            }
        }
    }
}
