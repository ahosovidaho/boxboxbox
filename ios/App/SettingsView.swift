import BoxCore
import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var live: LiveConnection
    @EnvironmentObject private var announcer: Announcer
    @EnvironmentObject private var local: LocalServer
    @AppStorage("server") private var server = ""
    @AppStorage("standalone") private var standalone = false
    @AppStorage("demo") private var demo = false
    @AppStorage("awake") private var awake = true
    @AppStorage("voice") private var voice = true
    @Environment(\.dismiss) private var dismiss
    @State private var address = ""
    @State private var ps5 = ""
    @State private var ps5Note: String?
    @State private var moving = false
    @State private var moved: String?
    @State private var sendBack = false

    var body: some View {
        NavigationStack {
            Form {
                source
                console
                if standalone { transfer }
                Section("Hlas a obrazovka") {
                    Toggle("Hlasový inženýr", isOn: $voice)
                    Button("Vyzkoušet hlas") { announcer.say("Box na konci tohoto kola, dotankovat +56,3 l, nasadit RS") }
                        .disabled(!voice)
                    Toggle("Nezhasínat displej", isOn: $awake)
                }
                Section {
                    Toggle("Ukázková data (závod Spa)", isOn: $demo)
                    LabeledContent("Aplikace", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "–")
                    LabeledContent("Server", value: live.server?.server ?? "–")
                    NavigationLink("Licence a původ") { LicencesView() }
                } header: {
                    Text("O aplikaci")
                } footer: {
                    Text("Ukázka přehrává závod ze Spa bez serveru a bez PS5.")
                }
            }
            .navigationTitle("Nastavení")
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Hotovo") { dismiss() } }
            }
            .onAppear {
                address = server
                ps5 = live.snapshot?.link?.configured ?? ""
            }
            .onDisappear(perform: saveAddress) // also when swiped away
        }
    }

    // MARK: Where it is computed

    private var source: some View {
        Section {
            Picker("Počítá", selection: $standalone) {
                Text("Mac").tag(false)
                Text("Tento iPhone").tag(true)
            }
            .pickerStyle(.segmented)
            TextField("Adresa Macu, např. 192.168.1.10:8099", text: $address)
                .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                .onSubmit(saveAddress)
            if standalone {
                LabeledContent("Server v aplikaci", value: localText)
                if case .failed = local.state { Button("Spustit znovu") { local.start() } }
            }
        } header: {
            Text("Server")
        } footer: {
            Text(standalone
                ? "Bez Macu: iPhone musí být na stejné Wi-Fi jako PS5 a aplikace otevřená, v pozadí se příjem zastaví. Adresa Macu slouží jen k přenosu dat."
                : "Adresa BOXBOXBOX na Macu, stejná jako v prohlížeči. Mimo domov přes Tailscale jeho adresa 100.x.x.x:8099.")
        }
    }

    private var localText: String {
        switch local.state {
        case .running: return "běží"
        case .starting: return "startuje…"
        case .stopped: return "zastaven"
        case .failed(let why): return why
        }
    }

    private func saveAddress() {
        let a = address.trimmingCharacters(in: .whitespacesAndNewlines)
        if a != server { server = a }
    }

    // MARK: PS5

    private var console: some View {
        Section {
            LabeledContent("Stav", value: Feed(live).title)
            if let ip = live.snapshot?.link?.ps5 { LabeledContent("Nalezená adresa", value: ip) }
            HStack {
                TextField("Adresa ručně (prázdné = hledat)", text: $ps5)
                    .keyboardType(.numbersAndPunctuation).autocorrectionDisabled()
                Button("Uložit", action: savePS5).disabled(live.status != .connected)
            }
        } header: {
            Text("PlayStation 5")
        } footer: {
            Text(ps5Note ?? Feed(live).advice ?? "Data z GT7 chodí.")
        }
    }

    private func savePS5() {
        guard let api = live.api else { return }
        let ip = ps5
        Task {
            do {
                try await api.setPS5(ip)
                ps5Note = ip.isEmpty ? "Uloženo, PS5 se hledá sama." : "Uloženo."
            } catch { ps5Note = error.localizedDescription }
        }
    }

    // MARK: Data from and to the Mac

    private var transfer: some View {
        Section {
            Button("Převzít data z Macu") { move(toMac: false) }
            Button("Poslat data do Macu") { sendBack = true }
            if moving { HStack { ProgressView(); Text("Přenáším…").foregroundStyle(.secondary) } }
        } header: {
            Text("Přenos dat")
        } footer: {
            Text(moved ?? "Tréninky, závody, tratě, nastavení aut, rekordní kola a měření. Jen se doplní, co na druhé straně chybí, nic se nepřepíše ani nesmaže. Záznamy jízd se kvůli velikosti nepřenášejí.")
        }
        .disabled(moving || local.state != .running)
        .confirmationDialog("Poslat data z iPhonu do Macu?", isPresented: $sendBack, titleVisibility: .visible) {
            Button("Poslat") { move(toMac: true) }
        } message: {
            Text("Mac si před doplněním uloží zálohu.")
        }
    }

    private func move(toMac: Bool) {
        saveAddress()
        guard let mac = BoxAPI.base(from: address).map({ BoxAPI(base: $0) }),
              let phone = BoxAPI.base(from: DataSource.localAddress).map({ BoxAPI(base: $0) }) else {
            moved = "Nejdřív vyplň adresu Macu."
            return
        }
        moving = true
        Task {
            do {
                let r = toMac ? try await phone.transfer(to: mac) : try await mac.transfer(to: phone)
                moved = r.text
            } catch { moved = "Přenos se nepovedl: \(error.localizedDescription)" }
            moving = false
        }
    }
}

struct LicencesView: View {
    @State private var text = ""

    var body: some View {
        ScrollView {
            Text(text).font(.system(size: 11, design: .monospaced)).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading).padding()
        }
        .navigationTitle("Licence a původ")
        .navigationBarTitleDisplayMode(.inline)
        .task {
            text = Bundle.main.url(forResource: "Licence", withExtension: "txt").flatMap { try? String(contentsOf: $0, encoding: .utf8) } ?? "–"
        }
    }
}
