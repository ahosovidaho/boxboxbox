import Foundation

/// What the data on the screen are worth: the way from GT7 to this app as one state.
public enum Feed: Equatable, Sendable {
    case demo
    /// No connection to the server; why
    case noServer(String)
    case connecting
    /// The server runs, the PS5 was not found yet
    case searching
    /// The console is known, GT7 sends nothing (off, another game, telemetry elsewhere)
    case silent(String)
    /// Data come, nobody drives (menu, replay, pause)
    case idle
    case driving

    @MainActor
    public init(_ live: LiveConnection) {
        self.init(status: live.status, snapshot: live.snapshot)
    }

    public init(status: LiveConnection.Status, snapshot s: Snapshot?) {
        switch status {
        case .demo: self = .demo
        case .idle, .connecting: self = .connecting
        case .failed(let why): self = .noServer(why)
        case .connected:
            guard let s else { self = .connecting; return }
            if s.live == true {
                self = s.driving ? .driving : .idle
            } else if let ip = s.link?.ps5, s.link?.configured != nil || s.link?.searching != true {
                self = .silent(ip)
            } else {
                self = .searching
            }
        }
    }

    /// The numbers are from now
    public var fresh: Bool {
        switch self {
        case .driving, .idle, .demo: return true
        default: return false
        }
    }

    /// Short, for the header and Settings
    public var title: String {
        switch self {
        case .demo: return "Ukázka"
        case .noServer: return "Bez serveru"
        case .connecting: return "Připojuji"
        case .searching: return "Hledám PS5"
        case .silent: return "Čekám na GT7"
        case .idle: return "Připraveno"
        case .driving: return "Živě"
        }
    }

    /// What to do about it; nil when everything works
    public var advice: String? {
        switch self {
        case .demo, .idle, .driving: return nil
        case .connecting: return "Připojuji se k serveru…"
        case .noServer(let why): return "Server nedostupný: \(why)"
        case .searching: return "Hledám PS5 v síti. Zapni konzoli i GT7 a zkontroluj, že je iPhone na stejné Wi-Fi."
        case .silent(let ip): return "PS5 \(ip) neposílá data. Spusť GT7; když běží, ověř adresu PS5 v Nastavení."
        }
    }
}
