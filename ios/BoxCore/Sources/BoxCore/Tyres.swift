import Foundation

/// Compounds as the server knows them (RS, SM, CH, IM, W) and as the Czech game writes them.
public enum Tyre {
    public static let wet = ["IM", "W"]

    /// "RS" → "závodní měkké"
    public static func name(_ c: String) -> String {
        if c == "IM" { return "přechodné" }
        if c == "W" { return "do deště" }
        guard c.count == 2, let k = c.first, let s = c.last,
              let kind = ["R": "závodní", "S": "sportovní", "C": "komfortní"][k],
              let soft = ["S": "měkké", "M": "střední", "H": "tvrdé"][s] else { return c }
        return kind + " " + soft
    }

    /// The abbreviation on the tyre screen of the Czech game: kind Z/S/K + M/S/T ("SS" is "SM" there)
    public static func inGame(_ c: String) -> String? {
        guard !wet.contains(c), c.count == 2, let k = c.first, let s = c.last,
              let kind = ["R": "Z", "S": "S", "C": "K"][k], let soft = ["S": "M", "M": "S", "H": "T"][s] else { return nil }
        return kind + soft
    }

    /// The three dry compounds to choose from: the kind on the car, else the one the race is about
    public static func choices(_ plan: Plan?) -> [String] {
        let known = [plan?.practice?.active == true ? plan?.practice?.compound : nil, plan?.compound, plan?.mandatory]
            + (plan?.options?.best?.stints.map { Optional($0.compound) } ?? [])
        let kind = known.compactMap { $0 }.first { c in c.count == 2 && !wet.contains(c) && "RSC".contains(c.prefix(1)) }?.prefix(1) ?? "R"
        return ["S", "M", "H"].map { kind + $0 }
    }
}
