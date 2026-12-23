import Foundation

// The JSON of the server (`docs/API.md`), snake_case keys decoded to camelCase. Almost every
// field is optional: an older or newer server with a field more or less must not break the app.

/// One update of the live data (`/ws`).
public struct Snapshot: Decodable, Sendable, Equatable {
    public var live: Bool?
    public var onTrack: Bool?
    public var paused: Bool?
    public var speedKmh: Double?
    public var rpm: Double?
    public var rpmAlertMin: Int?
    public var rpmAlertMax: Int?
    public var gear: Int?
    public var suggestedGear: Int?
    public var throttle: Double?
    public var brake: Double?
    public var tireTemp: [Double]?
    public var fuel: Double?
    public var fuelCapacity: Double?
    public var fuelPerLap: Double?
    public var fuelLapsLeft: Double?
    public var lap: Int?
    public var totalLaps: Int?
    public var currentLapMs: Int?
    public var lastLapMs: Int?
    public var bestLapMs: Int?
    public var liveDeltaMs: Int?
    public var laps: [Int]?
    public var lapsFull: [Bool]?
    public var position: Int?
    public var cars: Int?
    public var carName: String?
    public var strategy: Plan?
    public var link: Link?

    public init() {}

    /// The car is being driven right now (not the menu, a replay, the pause or lost data)
    public var driving: Bool { live == true && onTrack == true && paused != true }
    public var practice: Bool { strategy?.practice?.active == true }

    /// GT7 sends 0 for reverse and 15 for neutral
    public var gearText: String {
        switch gear {
        case nil: return "–"
        case 0?: return "R"
        case 15?: return "N"
        case let g?: return "\(g)"
        }
    }

    /// Without data from GT7 the last speed or delta must not look like the present: only what
    /// stays true (fuel, laps, the plan) is kept.
    public var shown: Snapshot { shown(fresh: true) }

    /// `fresh`: the connection to the server stands
    public func shown(fresh: Bool) -> Snapshot {
        guard live != true || !fresh else { return self }
        var s = self
        s.speedKmh = nil
        s.rpm = nil
        s.gear = nil
        s.liveDeltaMs = nil
        s.currentLapMs = nil
        return s
    }
}

/// Where the server gets its data from.
public struct Link: Decodable, Sendable, Equatable {
    /// Address set by hand; none = automatic search
    public var configured: String?
    /// The console in use, or the one found last time
    public var ps5: String?
    public var searching: Bool?
}

/// The race plan as it stands (the `strategy` of a snapshot).
public struct Plan: Decodable, Sendable, Equatable {
    public var race: String?
    public var totalLaps: Int?
    public var lapsLeft: Double?
    public var fuelPerLap: Double?
    public var fuelNeeded: Double?
    public var fuelMarginLaps: Double?
    public var stopsNeeded: Int?
    /// Earliest and latest lap to box for fuel
    public var window: [Int]?
    public var targetLap: Int?
    public var lapsToBox: Int?
    public var nextStopFuel: Double?
    /// Standing in the box: fuel to add now, for how many laps
    public var stopAdd: Double?
    public var stopAddLaps: Int?
    public var compound: String?
    public var stintLaps: Double?
    /// New tyres went on, the compound is only the plan's guess: ask the driver
    public var compoundAsk: Bool?
    public var tyreQuestion: Bool?
    public var mandatory: String?
    public var mandatoryDone: Bool?
    public var pitRequired: Bool?
    public var pitDone: Bool?
    public var wearNow: Double?
    public var wearLapsLeft: Double?
    public var wearLimit: Double?
    public var calls: [Call]?
    public var options: Options?
    /// "custom" when the calls follow the driver's own plan
    public var following: String?
    public var customNote: String?
    public var practice: PracticeState?
    /// GT7 runs another race than the planned one
    public var adhoc: Bool?

    public init() {}

    /// The most urgent call: box > warning (not the question about the tyres, which has its own
    /// buttons) > the next stop or the finish > the first one
    public var mainCall: Call? {
        let calls = calls ?? []
        return calls.first { $0.level == "box" }
            ?? calls.first { $0.level == "warn" && !$0.text.hasPrefix("Nasazeno") && !$0.text.hasPrefix("Zastávka?") }
            ?? calls.first { $0.text.hasPrefix("Box v kole") || $0.text.hasPrefix("Cíl") }
            ?? calls.first { $0.level != "warn" }
    }

    /// Fuel beyond the finish in laps: "+0,8 kola"
    public var margin: String? {
        fuelMarginLaps.map { ($0 >= 0 ? "+" : "−") + Fmt.num(abs($0)) + " kola" }
    }
}

public struct Call: Decodable, Sendable, Equatable, Hashable {
    /// "box", "warn" or "info"
    public var level: String
    public var text: String

    public init(level: String, text: String) {
        self.level = level
        self.text = text
    }
}

public struct Options: Decodable, Sendable, Equatable {
    public var best: StrategyOption?
    public var alternative: StrategyOption?
    public var second: StrategyOption?
}

public struct StrategyOption: Decodable, Sendable, Equatable {
    public var stints: [PlanStint]
    public var stops: [PlannedStop]
    public var cost: Double?
    /// Slower than the recommendation by, s
    public var delta: Double?
    public var overLimit: Bool?
    public var risks: [String]?
}

public struct PlanStint: Decodable, Sendable, Equatable {
    public var compound: String
    public var laps: Int
}

public struct PlannedStop: Decodable, Sendable, Equatable {
    /// Box at the end of this lap
    public var lap: Int
    public var compound: String
    /// Fuel to add, litres
    public var fuel: Double
}

public struct PracticeState: Decodable, Sendable, Equatable {
    public var active: Bool?
    public var track: String?
    public var compound: String?
    /// The mode follows GT7; switched by hand for this event
    public var auto: Bool?
    public var manual: Bool?
    /// "závod", "výzva", "časovka", "trénink"
    public var kind: String?
    /// Timed laps on the set
    public var setAge: Int?
    public var counting: Bool?
    /// Laps stored: changes with every new lap
    public var laps: Int?
    /// Laps not kept because no compound was chosen
    public var missedLaps: Int?
    public var layoutWarning: String?
    public var raceHint: String?
    public var record: PracticeRecord?
    public var question: TrackQuestion?
}

/// The latest personal record; the server writes it as `[lap end, ms, best before]`.
public struct PracticeRecord: Decodable, Sendable, Equatable {
    public var at: String
    public var ms: Int
    public var before: Int

    public init(from decoder: Decoder) throws {
        var c = try decoder.unkeyedContainer()
        at = try c.decode(String.self)
        ms = try c.decode(Int.self)
        before = try c.decode(Int.self)
    }
}

/// A layout driven for the first time: the driver says which one it is.
public struct TrackQuestion: Decodable, Sendable, Equatable {
    public var lengthM: Double?
}

/// `GET /api/practice`: figures per compound and the last laps of the car on the track.
public struct PracticeInfo: Decodable, Sendable, Equatable {
    public struct Summary: Decodable, Sendable, Equatable {
        public var compounds: [CompoundStats]?
        public var fuelPerLap: Double?
    }

    public struct Entry: Decodable, Sendable, Equatable {
        public var index: Int
        public var lap: PracticeLap
    }

    public var summary: Summary?
    public var laps: [Entry]?
}

public struct CompoundStats: Decodable, Sendable, Equatable {
    public var compound: String
    public var laps: Int?
    public var bestMs: Int?
    public var typicalMs: Int?
    /// Lost per lap of tyre age, s
    public var deg: Double?
    /// Laps a set lasts, entered by the driver; the longest run so far
    public var life: Int?
    public var maxAge: Int?
}

public struct PracticeLap: Decodable, Sendable, Equatable {
    public var at: String?
    public var compound: String?
    public var age: Int?
    public var ms: Int?
    public var fuel: Double?
    public var clean: Bool?
    public var counted: Bool?
}

/// What the transfer between two servers added.
public struct TransferReport: Decodable, Sendable, Equatable {
    public var laps: Int
    public var tracks: Int
    public var setups: Int
    public var races: Int
    public var references: Int
    public var files: Int

    public var text: String {
        let parts = [
            (laps, "tréninková kola"), (races, "závody"), (tracks, "tratě"), (setups, "nastavení aut"),
            (references, "referenční kola"), (files, "další soubory"),
        ].filter { $0.0 > 0 }.map { "\($0.1): \($0.0)" }
        return parts.isEmpty ? "Nic nového, všechno už tam je." : "Přidáno – " + parts.joined(separator: ", ") + "."
    }
}

/// `GET /api/version`
public struct ServerVersion: Decodable, Sendable, Equatable {
    public var server: String
    public var api: Int
}

public extension JSONDecoder {
    /// The decoder for everything the server sends
    static var box: JSONDecoder {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return d
    }
}
