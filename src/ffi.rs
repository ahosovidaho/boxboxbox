//! C interface for the iOS app (`ios/App/Boxboxbox-Bridging-Header.h`): the whole server in the
//! app's process, on 127.0.0.1. One server at a time; both calls block, so not on the main thread.

use crate::app::{self, Options};
use crate::config::{Config, DataPaths, Language};
use crate::{i18n, storage};
use std::ffi::{c_char, CStr, CString};
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::runtime::{Builder, Runtime};

struct Running {
    runtime: Runtime,
    coach: Option<JoinHandle<()>>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
/// A coach still busy with a lap when its server stopped: the next one waits for it
static LEFT: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

/// How long a stop waits for the recording and the coach to finish
const STOP_WAIT: Duration = Duration::from_secs(3);

fn start(data_dir: PathBuf, port: u16, tz: Option<String>) -> Result<(), String> {
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if running.is_some() {
        return Ok(());
    }
    // The zone files of iOS are not readable for sure: the app says the offset ("LOC-1")
    if let Some(tz) = tz {
        std::env::set_var("TZ", tz);
    }
    if let Some(coach) = LEFT.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = coach.join();
    }
    // Space in a phone is short: old recordings are cleaned unless the driver decided otherwise
    let paths = storage::Paths::new(&data_dir);
    if !data_dir.join("storage.json").exists() {
        let _ = storage::save_config(&paths, &storage::Config { auto_clean: true, ..storage::load_config(&paths) });
    }
    let config_file = data_dir.join("config.toml");
    let cfg = if config_file.exists() { Config::load(&config_file)? } else { Config { language: Language::Cs, ..Default::default() } };
    i18n::set(cfg.language, cfg.units);
    let data = DataPaths::resolve(Some(&data_dir), &cfg);
    let opts = Options {
        ps5: None,
        port: Some(port),
        hz: 30,
        behind_nat: false,
        record: true,
        coach: true,
        web_dir: None,
        demo: false,
        embedded: true,
    };
    let runtime = Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?;
    let mut server = runtime.block_on(app::prepare(opts, cfg, &config_file, data)).map_err(|e| e.to_string())?;
    let coach = server.coach.take();
    runtime.spawn(async move {
        if let Err(e) = server.run().await {
            eprintln!("{e}");
        }
    });
    *running = Some(Running { runtime, coach });
    Ok(())
}

fn stop() {
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(r) = running.take() else { return };
    let until = Instant::now() + STOP_WAIT;
    // Drops the telemetry loop with the tracker: the session is closed, the recorder ends, then
    // the coach (it may still finish the lap it is looking at)
    r.runtime.shutdown_timeout(Duration::from_secs(1));
    while r.coach.as_ref().is_some_and(|c| !c.is_finished()) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    *LEFT.lock().unwrap_or_else(|e| e.into_inner()) = r.coach.filter(|c| !c.is_finished());
}

/// # Safety
/// `p` is null or a C string.
unsafe fn text(p: *const c_char) -> Option<String> {
    (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned()).filter(|s| !s.is_empty())
}

/// Starts the server with its data in `data_dir`, dashboard on 127.0.0.1:`port`. `tz`: time zone
/// as POSIX text, or null. Returns null, or the error text (release it with [`boxbox_free`]).
///
/// # Safety
/// `data_dir` and `tz` are null or C strings.
#[no_mangle]
pub unsafe extern "C" fn boxbox_start(data_dir: *const c_char, port: u16, tz: *const c_char) -> *mut c_char {
    let (dir, tz) = (text(data_dir), text(tz));
    let res = std::panic::catch_unwind(|| match dir {
        Some(d) => start(PathBuf::from(d), port, tz),
        None => Err("data_dir missing".into()),
    })
    .unwrap_or_else(|_| Err("panic".into()));
    match res {
        Ok(()) => std::ptr::null_mut(),
        Err(e) => CString::new(e.replace('\0', " ")).unwrap_or_default().into_raw(),
    }
}

/// Stops the server: closes the recording and both ports. Does nothing when it is not running.
#[no_mangle]
pub extern "C" fn boxbox_stop() {
    let _ = std::panic::catch_unwind(stop);
}

/// Releases a text returned by [`boxbox_start`].
///
/// # Safety
/// `p` is null or came from [`boxbox_start`] and was not released yet.
#[no_mangle]
pub unsafe extern "C" fn boxbox_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn version(port: u16) -> Option<String> {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
        s.write_all(b"GET /api/version HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").ok()?;
        let mut out = String::new();
        s.read_to_string(&mut out).ok()?;
        Some(out)
    }

    #[test]
    fn starts_stops_and_starts_again() {
        let dir = std::env::temp_dir().join(format!("bbb-ffi-{}", std::process::id()));
        let c = CString::new(dir.to_str().unwrap()).unwrap();
        let port = 18_231;
        for _ in 0..2 {
            let e = unsafe { boxbox_start(c.as_ptr(), port, std::ptr::null()) };
            assert!(e.is_null(), "{:?}", unsafe { CStr::from_ptr(e) });
            assert!(version(port).is_some_and(|v| v.contains("\"api\"")));
            boxbox_stop();
            assert!(version(port).is_none(), "the port is closed");
            assert!(RUNNING.lock().unwrap().is_none());
        }
        assert!(dir.join("config.toml").exists());
        assert!(storage::load_config(&storage::Paths::new(&dir)).auto_clean);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
