import XCTest
@testable import BoxCore

/// The snapshots of the Spa race decode, and say what the dashboard said then.
final class SamplesTests: XCTestCase {
    func testAllSamplesDecode() {
        for name in Samples.names {
            XCTAssertNotNil(Samples.snapshot(name), name)
        }
    }

    func testAfterTheFirstStopTheCompoundIsAsked() throws {
        let s = try XCTUnwrap(Samples.snapshot("lap11"))
        XCTAssertEqual(s.lap, 11)
        XCTAssertEqual(s.totalLaps, 21)
        XCTAssertEqual(s.carName, "AMG GT3 '20")
        let p = try XCTUnwrap(s.strategy)
        XCTAssertEqual(p.compoundAsk, true)
        XCTAssertEqual(p.compound, "RS")
        XCTAssertEqual(p.targetLap, 15)
        XCTAssertEqual(p.calls?.first?.text, "Nasazeno RS? Potvrď směs (ťukni na ni).")
        XCTAssertNotNil(p.options?.best)
    }

    func testStandingInTheBoxSaysHowMuchToAdd() throws {
        let p = try XCTUnwrap(Samples.snapshot("stop10")?.strategy)
        XCTAssertEqual(p.stopAddLaps, 7)
        XCTAssertEqual(p.stopAdd ?? 0, 80.1, accuracy: 0.1)
        XCTAssertEqual(p.calls?.first?.level, "box")
    }

    func testTheFinish() throws {
        let p = try XCTUnwrap(Samples.snapshot("lap22")?.strategy)
        XCTAssertEqual(p.calls, [Call(level: "info", text: "Cíl – závod je dojetý.")])
    }

    func testAddressAndFormats() {
        let api = BoxAPI(base: BoxAPI.base(from: " 192.168.1.156:8099/ ")!)
        XCTAssertEqual(api.base.absoluteString, "http://192.168.1.156:8099")
        XCTAssertEqual(api.socket?.absoluteString, "ws://192.168.1.156:8099/ws")
        XCTAssertEqual(Fmt.lap(130159), "2:10.159")
        XCTAssertEqual(Fmt.num(11.087, 2), "11,09")
        XCTAssertEqual(Fmt.delta(-320), "−0,32")
    }
}

/// Data off the wire, the state of the connection, tyres and speech.
final class LogicTests: XCTestCase {
    private func snap(_ json: String) throws -> Snapshot {
        try JSONDecoder.box.decode(Snapshot.self, from: Data(json.utf8))
    }

    func testGear() throws {
        for (g, t) in [("0", "R"), ("15", "N"), ("4", "4"), ("null", "–")] {
            XCTAssertEqual(try snap(#"{"gear":\#(g)}"#).gearText, t)
        }
    }

    func testStaleNumbersAreNotShown() throws {
        let s = try snap(#"{"live":false,"gear":5,"speed_kmh":212.5,"fuel":40.0,"live_delta_ms":-200}"#)
        XCTAssertNil(s.shown.speedKmh)
        XCTAssertNil(s.shown.liveDeltaMs)
        XCTAssertEqual(s.shown.gearText, "–")
        XCTAssertEqual(s.shown.fuel, 40)
        // The connection is gone: the last snapshot still says "live"
        let last = try snap(#"{"live":true,"speed_kmh":212.5}"#)
        XCTAssertEqual(last.shown.speedKmh, 212.5)
        XCTAssertNil(last.shown(fresh: false).speedKmh)
    }

    func testFeed() throws {
        let f = { (j: String) in Feed(status: .connected, snapshot: try self.snap(j)) }
        XCTAssertEqual(try f(#"{"live":true,"on_track":true,"paused":false}"#), .driving)
        XCTAssertEqual(try f(#"{"live":true,"on_track":true,"paused":true}"#), .idle)
        XCTAssertEqual(try f(#"{"live":false,"link":{"configured":null,"ps5":null,"searching":true}}"#), .searching)
        XCTAssertEqual(try f(#"{"live":false,"link":{"configured":null,"ps5":"10.0.0.5","searching":true}}"#), .searching)
        XCTAssertEqual(try f(#"{"live":false,"link":{"configured":"10.0.0.5","ps5":"10.0.0.5","searching":false}}"#), .silent("10.0.0.5"))
        XCTAssertEqual(Feed(status: .failed("x"), snapshot: nil), .noServer("x"))
        XCTAssertFalse(Feed.searching.fresh)
    }

    func testTyres() throws {
        XCTAssertEqual(Tyre.inGame("SS"), "SM")
        XCTAssertEqual(Tyre.inGame("RM"), "ZS")
        XCTAssertNil(Tyre.inGame("IM"))
        XCTAssertEqual(Tyre.name("W"), "do deště")
        XCTAssertEqual(Tyre.choices(nil), ["RS", "RM", "RH"])
        // On intermediates the dry kind of the race is offered, never "IS" or "WH"
        let p = try snap(#"{"strategy":{"compound":"IM","mandatory":"SM"}}"#).strategy
        XCTAssertEqual(Tyre.choices(p), ["SS", "SM", "SH"])
    }

    private func race(_ lap: Int, _ text: String, level: String = "box", practice: Bool = false, live: Bool = true) throws -> Snapshot {
        try snap(#"{"live":\#(live),"on_track":true,"paused":false,"lap":\#(lap),"total_laps":20,"car_name":"M3","strategy":{"calls":[{"level":"\#(level)","text":"\#(text)"}],"practice":{"active":\#(practice)}}}"#)
    }

    func testCallsAreSaidOnce() throws {
        var b = CallBook()
        XCTAssertEqual(b.lines(try race(5, "DOTANKUJ +80,1")).map(\.urgent), [true])
        XCTAssertEqual(b.lines(try race(5, "DOTANKUJ +64,3")), [], "only the amount changed")
        XCTAssertEqual(b.lines(try race(6, "DOTANKUJ +64,3")).count, 1, "the next lap")
        XCTAssertEqual(b.lines(try race(6, "Povinná zastávka ještě neproběhla", level: "warn")).count, 1)
        XCTAssertEqual(b.lines(try race(7, "Povinná zastávka ještě neproběhla", level: "warn")), [])
        XCTAssertEqual(b.lines(try race(1, "Povinná zastávka ještě neproběhla", level: "warn")).count, 1, "a new race")
    }

    func testSilentInPracticeAndWithoutData() throws {
        var b = CallBook()
        XCTAssertEqual(b.lines(try race(5, "BOX", practice: true)), [])
        XCTAssertEqual(b.lines(try race(5, "BOX", live: false)), [])
        XCTAssertEqual(b.lines(try race(5, "Vyber závod", level: "warn")), [])
    }

    func testRecordIsNewsOnlyOnce() throws {
        let r = { (ms: Int) in try self.snap(#"{"live":true,"strategy":{"practice":{"active":true,"record":["2026-12-23 10:00",\#(ms),121000]}}}"#) }
        var b = CallBook()
        XCTAssertEqual(b.lines(try r(120_500)), [], "from before")
        XCTAssertEqual(b.lines(try r(120_250)).map(\.text), ["Nový osobní rekord, o 0,75 s"])
        XCTAssertEqual(b.lines(try r(120_250)), [])
    }

    func testSpeech() {
        XCTAssertEqual(Speech.spoken("DOTANKUJ +80,1 (na 7 kol)"), "DOTANKUJ plus 80 celá 1 na 7 kol")
        XCTAssertEqual(Speech.spoken("Nasazeno RS? Potvrď směs"), "Nasazeno závodní měkké? Potvrď směs")
        XCTAssertEqual(Speech.spoken("Porsche 911 RSR"), "Porsche 911 RSR")
    }

    func testPractice() throws {
        let i = try JSONDecoder.box.decode(PracticeInfo.self, from: Data(#"{"state":{},"car":1,"summary":{"compounds":[{"compound":"RS","laps":4,"best_ms":120000,"typical_ms":120400,"deg":0.12,"max_age":6}],"fuel_per_lap":4.2},"laps":[{"index":3,"lap":{"at":"x","ms":120000,"compound":"RS","clean":true,"counted":true,"fuel":4.2}}]}"#.utf8))
        XCTAssertEqual(i.summary?.compounds?.first?.typicalMs, 120_400)
        XCTAssertEqual(i.laps?.first?.lap.ms, 120_000)
        let p = try snap(#"{"strategy":{"practice":{"active":true,"auto":true,"manual":false}}}"#).strategy?.practice
        XCTAssertEqual(DriveMode(p), .auto)
        XCTAssertNil(BoxAPI.base(from: " / "))
        XCTAssertEqual(TransferReport(laps: 0, tracks: 0, setups: 0, races: 0, references: 0, files: 0).text, "Nic nového, všechno už tam je.")
    }

    /// Against a running server (`BOX_SERVER=127.0.0.1:18099 swift test`): the wire is what the models expect.
    @MainActor
    func testAgainstAServer() async throws {
        guard let a = ProcessInfo.processInfo.environment["BOX_SERVER"], let base = BoxAPI.base(from: a) else { throw XCTSkip("no server") }
        let api = BoxAPI(base: base)
        let v = try await api.serverVersion()
        XCTAssertEqual(v.api, BoxAPI.version)
        _ = try await api.practice()
        try await api.setMode(.practice)
        try await api.setPS5("127.0.0.9")
        do { try await api.setPS5("nesmysl"); XCTFail("accepted") } catch let e as ServerError { XCTAssertTrue(e.text.contains("ps5_ip")) }
        try await api.setPS5("")
        try await api.setMode(.auto)
        let r = try await api.transfer(to: api)
        XCTAssertEqual(r.laps, 0)
        #if canImport(Combine) // libcurl on Linux has no WebSocket
        let live = LiveConnection()
        live.connect(to: a)
        try await Task.sleep(nanoseconds: 2_500_000_000)
        XCTAssertEqual(live.status, .connected)
        XCTAssertNotNil(live.snapshot?.strategy)
        #endif
    }
}
