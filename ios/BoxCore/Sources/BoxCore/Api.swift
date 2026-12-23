import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// The HTTP API of the server (`docs/API.md`).
public struct BoxAPI: Sendable {
    /// The API version this app was written for (`API_VERSION` of the server)
    public static let version = 1

    public let base: URL

    public init(base: URL) {
        self.base = base
    }

    /// "192.168.1.156:8099" or "http://…" → the server's base URL
    public static func base(from address: String) -> URL? {
        var a = address.trimmingCharacters(in: .whitespacesAndNewlines)
        while a.hasSuffix("/") { a.removeLast() }
        if a.isEmpty { return nil }
        if !a.contains("://") { a = "http://" + a }
        guard let u = URL(string: a), let host = u.host, !host.isEmpty else { return nil }
        return u
    }

    /// ws://…/ws of the same server
    public var socket: URL? {
        guard var c = URLComponents(url: base, resolvingAgainstBaseURL: false) else { return nil }
        c.scheme = c.scheme == "https" ? "wss" : "ws"
        c.path = "/ws"
        return c.url
    }

    public func serverVersion() async throws -> ServerVersion {
        let (data, _) = try await URLSession.shared.data(from: base.appendingPathComponent("api/version"))
        return try JSONDecoder.box.decode(ServerVersion.self, from: data)
    }

    /// The compound on the car now (confirms or corrects the plan's guess after a stop)
    public func setCompound(_ compound: String) async throws {
        try await action(["action": "compound", "compound": compound])
    }

    public func action(_ body: [String: String]) async throws {
        try await post("api/strategy/action", body)
    }

    public func practice() async throws -> PracticeInfo {
        let data = try await send(URLRequest(url: base.appendingPathComponent("api/practice")))
        return try JSONDecoder.box.decode(PracticeInfo.self, from: data)
    }

    /// Mode by hand, or left to GT7 again
    public func setMode(_ mode: DriveMode) async throws {
        if mode == .auto {
            try await action(["action": "practice_auto", "value": "1"])
        } else {
            try await action(["action": "practice", "value": mode == .practice ? "1" : "0"])
        }
    }

    /// Address of the PS5; empty = automatic search
    public func setPS5(_ ip: String) async throws {
        try await post("api/settings", ["ps5_ip": ip.trimmingCharacters(in: .whitespacesAndNewlines)])
    }

    /// Everything the server at `self` learnt goes to `other`, which adds what it does not have.
    public func transfer(to other: BoxAPI) async throws -> TransferReport {
        var get = URLRequest(url: base.appendingPathComponent("api/transfer"))
        get.timeoutInterval = 120
        let bundle = try await send(get)
        var put = URLRequest(url: other.base.appendingPathComponent("api/transfer"))
        put.httpMethod = "POST"
        put.timeoutInterval = 120
        put.setValue("application/gzip", forHTTPHeaderField: "Content-Type")
        put.httpBody = bundle
        return try JSONDecoder.box.decode(TransferReport.self, from: try await send(put))
    }

    @discardableResult
    private func post(_ path: String, _ body: [String: String]) async throws -> Data {
        var r = URLRequest(url: base.appendingPathComponent(path))
        r.httpMethod = "POST"
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        r.httpBody = try JSONSerialization.data(withJSONObject: body)
        return try await send(r)
    }

    /// The body of a successful answer; the server's own words when it refuses.
    private func send(_ r: URLRequest) async throws -> Data {
        let (data, resp) = try await URLSession.shared.data(for: r)
        if let h = resp as? HTTPURLResponse, h.statusCode >= 400 {
            struct Refusal: Decodable { var error: String }
            let text = (try? JSONDecoder().decode(Refusal.self, from: data))?.error
            throw ServerError(text: text ?? (h.statusCode == 404 ? "Server tohle ještě neumí – aktualizuj ho." : "Chyba serveru \(h.statusCode)"))
        }
        return data
    }
}

public struct ServerError: LocalizedError, Equatable {
    public var text: String
    public var errorDescription: String? { text }
}

public enum DriveMode: String, CaseIterable, Sendable {
    case auto, practice, race

    /// What is set on the server
    public init(_ p: PracticeState?) {
        if p?.auto == true, p?.manual != true { self = .auto } else { self = p?.active == true ? .practice : .race }
    }
}
