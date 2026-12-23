import Foundation

/// Decides what the race engineer says aloud: every call once, a box call again on the next lap,
/// nothing while nobody drives and no race calls in practice.
public struct CallBook: Sendable {
    public struct Line: Equatable, Sendable {
        public var text: String
        public var urgent: Bool
    }

    private var said: Set<String> = []
    private var lap = 0
    private var total = 0
    private var car: String?
    private var record: PracticeRecord?
    private var recordKnown = false

    public init() {}

    public mutating func lines(_ s: Snapshot) -> [Line] {
        guard let plan = s.strategy else { return [] }
        var out: [Line] = []
        // The record that was there when the app started is no news
        let rec = plan.practice?.record
        if recordKnown, let rec, rec != record {
            out.append(Line(text: "Nový osobní rekord, o \(Fmt.num(Double(rec.before - rec.ms) / 1000, 2)) s", urgent: false))
        }
        record = rec
        recordKnown = true

        guard s.driving else { return out }
        let lap = s.lap ?? 0
        // Another race or car, or the lap counter back: everything may be said again
        if lap < self.lap || (s.totalLaps ?? 0) != total && lap <= 1 || s.carName != car { said.removeAll() }
        self.lap = lap
        total = s.totalLaps ?? 0
        car = s.carName

        if s.practice {
            if let hint = plan.practice?.raceHint, said.insert("hint").inserted { out.append(Line(text: hint, urgent: false)) }
            return out
        }
        for c in plan.calls ?? [] where c.level == "box" || c.level == "warn" {
            // Instructions for the hands, not for the ears
            if ["Vyber", "Nastav", "Zastávka?"].contains(where: c.text.hasPrefix) { continue }
            // The amount of fuel changes while refuelling, the call stays the same
            let words = c.text.replacingOccurrences(of: "[0-9]+([,.][0-9]+)?", with: "#", options: .regularExpression)
            if said.insert(c.level == "box" ? "box|\(lap)|\(words)" : "warn|\(words)").inserted {
                out.append(Line(text: c.text, urgent: c.level == "box"))
            }
        }
        return out
    }
}

/// Written text → what sounds right in Czech.
public enum Speech {
    public static func spoken(_ text: String) -> String {
        var t = text
        func re(_ pattern: String, _ with: String) {
            t = t.replacingOccurrences(of: pattern, with: with, options: .regularExpression)
        }
        for c in ["RS", "RM", "RH", "SS", "SM", "SH", "CS", "CM", "CH", "IM"] {
            re("\\b\(c)\\b", Tyre.name(c))
        }
        re("([0-9]),([0-9])", "$1 celá $2")
        re("([0-9])\\s*[lL]\\b", "$1 litru")
        re("/\\s*kolo", " na kolo")
        re("([0-9])\\s*s\\b", "$1 sekundy")
        re("%", " procent")
        re("[≈~]", "asi ")
        re("\\+", "plus ")
        re("−", "minus ")
        re("[·–—]", ", ")
        re("[„“\"()]", "")
        re("\\s+", " ")
        re("\\s+([,.!?])", "$1")
        return t.trimmingCharacters(in: .whitespaces)
    }
}
