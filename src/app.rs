//! The server: telemetry, recording, strategy, coach and dashboard put together. Started by the
//! command line program (`main.rs`) and inside the iOS app ([`crate::ffi`]).

use crate::config::{Config, DataPaths};
use crate::session::{self, recorder::Recorder, tracker::Tracker};
use crate::{coach, demo, perf, strategy, telemetry, tr, web};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tokio::sync::watch;

pub struct Options {
    /// Beats the address in the configuration
    pub ps5: Option<Ipv4Addr>,
    pub port: Option<u16>,
    pub hz: u32,
    pub behind_nat: bool,
    pub record: bool,
    pub coach: bool,
    pub web_dir: Option<PathBuf>,
    pub demo: bool,
    /// Inside the iOS app: the dashboard only for the app itself (127.0.0.1), and the PS5 is
    /// looked for address by address (iOS lets an app broadcast only with a permission by Apple)
    pub embedded: bool,
}

/// Ready to serve the dashboard.
pub struct Server {
    listener: tokio::net::TcpListener,
    state: web::api::AppState,
    /// Ends after the recorder, i.e. once the telemetry is stopped
    pub coach: Option<JoinHandle<()>>,
}

impl Server {
    pub async fn run(self) -> std::io::Result<()> {
        web::server::serve(self.listener, self.state).await
    }
}

/// Opens the ports and starts recording, coach and telemetry. Needs a running tokio runtime;
/// everything ends with it (dropping the runtime closes the recording, then the coach stops).
pub async fn prepare(opts: Options, cfg: Config, config_file: &Path, data: DataPaths) -> std::io::Result<Server> {
    let demo = opts.demo;
    if !config_file.exists() {
        match cfg.save(config_file) {
            Ok(()) => {
                let f = config_file.display();
                println!("{}", tr!("Konfiguration angelegt: {f}", "Configuration created: {f}", "Konfigurace vytvořena: {f}"));
            }
            Err(e) => {
                let f = config_file.display();
                eprintln!(
                    "{}",
                    tr!(
                        "Konfiguration nicht angelegt ({f}): {e}",
                        "Configuration not created ({f}): {e}",
                        "Konfigurace nevytvořena ({f}): {e}"
                    )
                );
            }
        }
    } else {
        let f = config_file.display();
        println!("{}", tr!("Konfiguration: {f}", "Configuration: {f}", "Konfigurace: {f}"));
    }
    let d = data.root.display();
    println!("{}", tr!("Daten: {d}", "Data: {d}", "Data: {d}"));

    let port = opts.port.unwrap_or(cfg.http_port);
    // Both ports before anything is started: a taken port leaves nothing running
    let listener = web::server::bind(port, opts.embedded).await?;
    let sock = if demo { None } else { Some(telemetry::bind(!opts.embedded).await?) };
    let (ps5_tx, ps5_rx) = watch::channel(opts.ps5.or(cfg.ps5()));
    let (publisher, feeds) = web::Publisher::new();
    let recording = opts.record && !demo;
    let mut coach_thread = None;
    // The coach runs in its own thread; the recorder wakes it when a lap or session ends.
    let wake = (recording && opts.coach).then(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        let c = coach::worker::Coach::new(data.recordings.clone(), data.coach_feed.clone());
        coach_thread = Some(std::thread::spawn(move || c.run(rx)));
        tx
    });
    let recorder = recording.then(|| Recorder::start(data.recordings.clone(), wake));
    let perf_store = perf::Store::new(data.perf.clone());
    // Demo data is measured live but not stored
    let mut tracker = Tracker::new(recorder, (!demo).then(|| perf_store.clone()));
    // Demo: strategy works but nothing is stored
    let strategy = strategy::Strategy::load((!demo).then(|| data.root.join("strategy.json"))).shared();
    tracker.set_strategy(strategy.clone());
    let replay = session::replay::shared(coach::reference::root(&data.root));
    if !demo {
        tracker.set_replay(replay.clone());
    }

    if let Some(sock) = sock {
        let source = telemetry::Source { behind_nat: opts.behind_nat, scan: opts.embedded };
        tokio::spawn(telemetry::run(sock, source, ps5_rx, data.state.clone(), tracker, publisher));
    } else {
        println!("{}", tr!("Demo-Modus: simulierte Telemetrie", "Demo mode: simulated telemetry", "Demo režim: simulovaná telemetrie"));
        tokio::spawn(demo::run(tracker, publisher));
    }

    let state = web::api::AppState {
        feeds,
        hz: opts.hz.clamp(1, 60),
        web_dir: opts.web_dir,
        perf: perf_store,
        strategy,
        replay,
        settings: Arc::new(web::api::Settings { config: Mutex::new(cfg), config_file: config_file.to_path_buf(), data, ps5: ps5_tx, port }),
    };
    Ok(Server { listener, state, coach: coach_thread })
}
