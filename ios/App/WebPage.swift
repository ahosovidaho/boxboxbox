import BoxCore
import SwiftUI
import WebKit

/// The server's web dashboard inside the app (everything that is not native yet).
struct DashboardPage: View {
    let visible: Bool
    @EnvironmentObject private var local: LocalServer
    @AppStorage("server") private var server = ""
    @AppStorage("standalone") private var standalone = false
    @AppStorage("demo") private var demo = false
    @Environment(\.scenePhase) private var phase
    @State private var wake = 0
    /// The server in the app was up once: the page stays over its restarts (it reconnects itself)
    @State private var started = false
    /// Why the page did not load
    @State private var problem: String?

    var body: some View {
        ZStack {
            Theme.bg.ignoresSafeArea()
            if demo {
                hint("Dashboard potřebuje server", "S ukázkovými daty je k dispozici jen obrazovka Závod. Vypni je v Nastavení.")
            } else if standalone, case .failed(let why) = local.state {
                hint("Server v aplikaci se nespustil", why)
            } else if standalone, !started {
                ProgressView().tint(Theme.dim)
            } else if let url = BoxAPI.base(from: DataSource.address(standalone: standalone, server: server)) {
                WebPage(url: url, wake: wake, visible: visible) { problem = $0 }
                    .padding(.bottom, 26) // room for the page dots
                if let problem {
                    ZStack {
                        Theme.bg.ignoresSafeArea()
                        VStack(spacing: 16) {
                            hint("Server nedostupný", problem)
                            Button("Zkusit znovu", action: retry).buttonStyle(.borderedProminent).tint(Theme.red)
                        }
                    }
                }
            } else {
                hint("Chybí adresa serveru", "Zadej ji v Nastavení na obrazovce Závod.")
            }
        }
        .onChange(of: phase) { _, p in if p == .active, problem != nil { retry() } }
        .onChange(of: server) { _, _ in problem = nil }
        .onChange(of: standalone) { _, _ in problem = nil }
        .onChange(of: local.state, initial: true) { _, s in
            if s == .running { started = true; retry() }
        }
    }

    private func retry() {
        problem = nil
        wake += 1
    }

    private func hint(_ title: String, _ text: String) -> some View {
        VStack(spacing: 8) {
            Text(title).font(.headline).foregroundStyle(Theme.text)
            Text(text).font(.footnote).foregroundStyle(Theme.dim).multilineTextAlignment(.center)
        }
        .padding(32)
    }
}

/// WKWebView with a dark background (no white flash) that reloads when the address changes
/// and, after a failed load, when `wake` changes.
struct WebPage: UIViewRepresentable {
    let url: URL
    let wake: Int
    let visible: Bool
    let onFail: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.allowsInlineMediaPlayback = true
        config.mediaTypesRequiringUserActionForPlayback = [] // braking tones without a tap
        let web = WKWebView(frame: .zero, configuration: config)
        web.isOpaque = false
        web.backgroundColor = .black
        web.scrollView.backgroundColor = .black
        web.scrollView.contentInsetAdjustmentBehavior = .never
        web.navigationDelegate = context.coordinator
        web.uiDelegate = context.coordinator // confirm() of the mode switch, alert()
        #if DEBUG
        web.isInspectable = true // Safari → Vývojář → simulátor
        #endif
        context.coordinator.wake = wake
        context.coordinator.visible = visible
        context.coordinator.onFail = onFail
        context.coordinator.load(url, in: web)
        return web
    }

    func updateUIView(_ web: WKWebView, context: Context) {
        let c = context.coordinator
        let retry = c.failed && c.wake != wake
        c.wake = wake
        c.onFail = onFail
        if c.visible != visible {
            c.visible = visible
            c.tell(web)
        }
        if c.loaded != url || retry { c.load(url, in: web) }
    }

    final class Coordinator: NSObject, WKNavigationDelegate, WKUIDelegate, WKDownloadDelegate {
        var loaded: URL?
        var failed = false
        var wake = 0
        var visible = true
        var onFail: (String) -> Void = { _ in }
        /// The file under way and the page it came from
        private var file: URL?
        private weak var page: WKWebView?

        func load(_ url: URL, in web: WKWebView) {
            loaded = url
            failed = false
            // ?app=1: the web keeps its top nav on every page (the app owns sideways swipes)
            var c = URLComponents(url: url, resolvingAgainstBaseURL: false)
            c?.queryItems = [URLQueryItem(name: "app", value: "1")]
            let page = c?.url ?? url
            web.load(URLRequest(url: page, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 10))
        }

        // Without these WKWebView answers every alert/confirm/prompt silently with "no".

        func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String,
                     initiatedByFrame _: WKFrameInfo, completionHandler: @escaping () -> Void) {
            let a = UIAlertController(title: nil, message: message, preferredStyle: .alert)
            a.addAction(UIAlertAction(title: "OK", style: .default) { _ in completionHandler() })
            present(a, from: webView) { completionHandler() }
        }

        func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String,
                     initiatedByFrame _: WKFrameInfo, completionHandler: @escaping (Bool) -> Void) {
            let a = UIAlertController(title: nil, message: message, preferredStyle: .alert)
            a.addAction(UIAlertAction(title: "Zrušit", style: .cancel) { _ in completionHandler(false) })
            a.addAction(UIAlertAction(title: "OK", style: .default) { _ in completionHandler(true) })
            present(a, from: webView) { completionHandler(false) }
        }

        func webView(_ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?,
                     initiatedByFrame _: WKFrameInfo, completionHandler: @escaping (String?) -> Void) {
            let a = UIAlertController(title: nil, message: prompt, preferredStyle: .alert)
            a.addTextField { $0.text = defaultText }
            a.addAction(UIAlertAction(title: "Zrušit", style: .cancel) { _ in completionHandler(nil) })
            a.addAction(UIAlertAction(title: "OK", style: .default) { _ in completionHandler(a.textFields?.first?.text) })
            present(a, from: webView) { completionHandler(nil) }
        }

        /// Shows the dialog over the topmost screen; `fallback` answers when there is none.
        private func present(_ a: UIViewController, from web: WKWebView, fallback: () -> Void) {
            var top = web.window?.rootViewController
            while let next = top?.presentedViewController { top = next }
            guard let top else { return fallback() }
            top.present(a, animated: true)
        }

        // MARK: Loading

        func webView(_ web: WKWebView, didFinish _: WKNavigation!) {
            tell(web)
        }

        func webView(_: WKWebView, didFailProvisionalNavigation _: WKNavigation!, withError error: Error) {
            // A download or a newer address took over: not a failure of the page
            let e = error as NSError
            if e.code == NSURLErrorCancelled || e.domain == "WebKitErrorDomain" { return }
            failed = true
            onFail(error.localizedDescription)
        }

        /// iOS takes the memory of a page in the background: load it again, or it stays black.
        func webViewWebContentProcessDidTerminate(_ web: WKWebView) {
            if let loaded { load(loaded, in: web) }
        }

        /// Off the screen the page draws nothing (battery).
        func tell(_ web: WKWebView) {
            web.evaluateJavaScript("window.boxVisible && window.boxVisible(\(visible))", completionHandler: nil)
        }

        // MARK: Files (a reference lap, the page of a race): saved and offered to share

        func webView(_: WKWebView, decidePolicyFor action: WKNavigationAction,
                     decisionHandler: @escaping @MainActor @Sendable (WKNavigationActionPolicy) -> Void) {
            decisionHandler(action.shouldPerformDownload ? .download : .allow)
        }

        func webView(_: WKWebView, decidePolicyFor response: WKNavigationResponse,
                     decisionHandler: @escaping @MainActor @Sendable (WKNavigationResponsePolicy) -> Void) {
            let disposition = (response.response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Disposition") ?? ""
            decisionHandler(disposition.hasPrefix("attachment") || !response.canShowMIMEType ? .download : .allow)
        }

        func webView(_ web: WKWebView, navigationAction _: WKNavigationAction, didBecome download: WKDownload) {
            page = web
            download.delegate = self
        }

        func webView(_ web: WKWebView, navigationResponse _: WKNavigationResponse, didBecome download: WKDownload) {
            page = web
            download.delegate = self
        }

        func download(_: WKDownload, decideDestinationUsing _: URLResponse, suggestedFilename: String,
                      completionHandler: @escaping @MainActor @Sendable (URL?) -> Void) {
            let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            file = dir.appendingPathComponent(suggestedFilename)
            completionHandler(file)
        }

        func downloadDidFinish(_: WKDownload) {
            guard let file, let page else { return }
            let share = UIActivityViewController(activityItems: [file], applicationActivities: nil)
            // iPad shows it as a bubble that needs a place
            share.popoverPresentationController?.sourceView = page
            share.popoverPresentationController?.sourceRect = CGRect(x: page.bounds.midX, y: page.bounds.midY, width: 1, height: 1)
            present(share, from: page) {}
        }

        func download(_: WKDownload, didFailWithError error: Error, resumeData _: Data?) {
            guard let page else { return }
            let a = UIAlertController(title: "Soubor se nestáhl", message: error.localizedDescription, preferredStyle: .alert)
            a.addAction(UIAlertAction(title: "OK", style: .default))
            present(a, from: page) {}
        }
    }
}
