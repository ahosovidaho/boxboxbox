//! The command line program. The server itself is in the library ([`boxboxbox::app`]), which the
//! iOS app embeds.

use boxboxbox::app::{self, Options};
use boxboxbox::config::{self, Config, DataPaths};
use boxboxbox::{coach, i18n, perf, tr};
use clap::{Parser, Subcommand};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "boxboxbox", version, about = "Telemetry dashboard, race strategy and driving coach for Gran Turismo 7")]
struct Args {
    #[command(subcommand)]
    command: Option<Command>,

    /// IP address of the PS5 [default: from config.toml, otherwise automatic search]
    #[arg(long, global = true)]
    ps5: Option<Ipv4Addr>,

    /// HTTP port of the dashboard [default: from config.toml, otherwise 8080]
    #[arg(long, global = true)]
    port: Option<u16>,

    /// Data folder for sessions, coach and measurements [default: from config.toml, otherwise the OS data folder]
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,

    /// Configuration file [default: config.toml in the OS config folder]
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    /// Dashboard updates per second (max. 60)
    #[arg(long, global = true, default_value_t = 30)]
    hz: u32,

    /// Telemetry arrives through a port forward (Docker Desktop) that rewrites the sender address:
    /// accept packets from any sender and use the PS5 address from --ps5
    #[arg(long, global = true)]
    behind_nat: bool,

    /// Do not record laps
    #[arg(long, global = true)]
    no_record: bool,

    /// Do not run the coach
    #[arg(long, global = true)]
    no_coach: bool,

    /// Serve the dashboard from this folder instead of the built-in copy (development, e.g. `--web-dir web`)
    #[arg(long, global = true)]
    web_dir: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Simulated telemetry instead of the PS5 (nothing is recorded)
    Demo,
    /// Analysis on the console: a session folder (corner comparison) or a lap file (driving style)
    Analyze {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Run only the coach (without the server)
    Coach {
        /// Analyse all pending laps and sessions once, then exit
        #[arg(long)]
        once: bool,
    },
    /// Find measurement runs (0–100, braking …) in recorded sessions or lap files
    Perf {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Store the runs found (they then show up on dashboard page 4)
        #[arg(long)]
        save: bool,
    },
    /// Show the configuration file, the data folder and the settings in effect
    Config,
}

fn main() {
    let args = Args::parse();
    let config_file = args.config.clone().unwrap_or_else(config::default_config_file);
    let cfg = match Config::load(&config_file) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}", tr!("Fehler in der Konfiguration: {e}", "Error in the configuration: {e}", "Chyba v konfiguraci: {e}"));
            std::process::exit(2);
        }
    };
    i18n::set(cfg.language, cfg.units);
    let data = DataPaths::resolve(args.data_dir.as_deref(), &cfg);

    match args.command {
        Some(Command::Analyze { ref paths }) => {
            // Exit quietly when the output is piped into e.g. `head` (only here: the server needs
            // the default "ignore SIGPIPE" for its sockets).
            #[cfg(unix)]
            unsafe {
                libc::signal(libc::SIGPIPE, libc::SIG_DFL);
            }
            for path in paths {
                let res = if path.is_dir() { coach::report::session(path) } else { coach::report::lap_file(path) };
                if let Err(e) = res {
                    eprintln!("{}: {e}", path.display());
                }
            }
        }
        Some(Command::Coach { once }) => {
            let mut c = coach::worker::Coach::new(data.recordings.clone(), data.coach_feed.clone());
            if once {
                c.tick();
            } else {
                let (_wake_tx, wake_rx) = std::sync::mpsc::channel();
                c.run(wake_rx);
            }
        }
        Some(Command::Perf { ref paths, save }) => {
            let store = save.then(|| perf::Store::new(data.perf.clone()));
            perf::cli::run(paths, store.as_ref());
        }
        Some(Command::Config) => print_config(&config_file, &cfg, &data),
        Some(Command::Demo) => run_server(&args, cfg, &config_file, data, true),
        None => run_server(&args, cfg, &config_file, data, false),
    }
}

fn print_config(file: &Path, cfg: &Config, data: &DataPaths) {
    let state = config::State::load(&data.state);
    let (f, missing) = (
        file.display(),
        if file.exists() {
            String::new()
        } else {
            tr!(" (noch nicht angelegt, Standardwerte)", " (not created yet, defaults)", " (zatím nevytvořena, výchozí hodnoty)")
        },
    );
    let ps5 = match (cfg.ps5(), state.ps5_found) {
        (Some(ip), _) => tr!("{ip} (fest eingestellt)", "{ip} (fixed)", "{ip} (pevná)"),
        (None, Some(ip)) => tr!(
            "automatische Suche, zuletzt gefunden: {ip}",
            "automatic search, last found: {ip}",
            "automatické hledání, naposledy nalezena: {ip}"
        ),
        (None, None) => tr!("automatische Suche", "automatic search", "automatické hledání"),
    };
    let (d, port, lang, units) = (data.root.display(), cfg.http_port, cfg.language.as_str(), cfg.units.as_str());
    println!("{}", tr!("Konfiguration: {f}{missing}", "Configuration: {f}{missing}", "Konfigurace: {f}{missing}"));
    println!("{}", tr!("Datenordner:   {d}", "Data folder:   {d}", "Složka dat:    {d}"));
    println!("PS5:           {ps5}");
    println!("Port:          {port}");
    println!(
        "{}",
        tr!(
            "Sprache:       {lang}, Einheiten: {units}",
            "Language:      {lang}, units: {units}",
            "Jazyk:         {lang}, jednotky: {units}"
        )
    );
}

#[tokio::main]
async fn run_server(args: &Args, cfg: Config, config_file: &Path, data: DataPaths, demo: bool) {
    let opts = Options {
        ps5: args.ps5,
        port: args.port,
        hz: args.hz,
        behind_nat: args.behind_nat,
        record: !args.no_record,
        coach: !args.no_coach,
        web_dir: args.web_dir.clone(),
        demo,
        embedded: false,
    };
    let res = match app::prepare(opts, cfg, config_file, data).await {
        Ok(server) => server.run().await,
        Err(e) => Err(e),
    };
    if let Err(e) = res {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
