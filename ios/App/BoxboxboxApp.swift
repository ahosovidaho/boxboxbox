import BoxCore
import SwiftUI
import UIKit

@main
struct BoxboxboxApp: App {
    @StateObject private var live = LiveConnection()
    @StateObject private var announcer = Announcer()
    @StateObject private var local = LocalServer()
    @AppStorage("server") private var server = ""
    @AppStorage("standalone") private var standalone = false
    @AppStorage("demo") private var demo = false
    @AppStorage("awake") private var awake = true
    @Environment(\.scenePhase) private var phase
    /// iOS drops the connection only in the background; Control Center or a notification does not
    @State private var wasInBackground = false

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(live)
                .environmentObject(announcer)
                .environmentObject(local)
                .preferredColorScheme(.dark)
                .onAppear(perform: start)
                .onChange(of: phase) { _, p in
                    if p == .active, wasInBackground {
                        wasInBackground = false
                        start()
                    }
                    if p == .background {
                        wasInBackground = true
                        local.stopSoon()
                    }
                    UIApplication.shared.isIdleTimerDisabled = p == .active && awake
                }
                .onChange(of: server) { _, _ in start() }
                .onChange(of: standalone) { _, _ in start() }
                .onChange(of: demo) { _, _ in start() }
                .onChange(of: local.state) { _, s in
                    if s == .running, standalone, !demo { live.connect(to: DataSource.localAddress) }
                }
                .onChange(of: awake) { _, v in UIApplication.shared.isIdleTimerDisabled = v }
                .onReceive(live.$snapshot) { s in
                    if let s { announcer.update(s) }
                }
        }
    }

    private func start() {
        if demo {
            local.stop()
            live.startDemo()
        } else if standalone {
            // The connection follows when the server is up (onChange of its state)
            if local.state == .running { live.connect(to: DataSource.localAddress) } else { live.stop() }
            local.start()
        } else {
            local.stop()
            live.connect(to: server)
        }
        UIApplication.shared.isIdleTimerDisabled = awake
    }
}
