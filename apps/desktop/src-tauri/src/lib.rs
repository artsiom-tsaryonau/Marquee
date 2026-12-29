mod background;
mod commands;

use marquee_core::server::{self, Assets};
use marquee_core::{owner, Core};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

pub struct AppState {
    pub core: Arc<Core>,
    /// The browser address, once something has asked for it.
    pub web_url: Arc<std::sync::Mutex<Option<String>>>,
    pub music_server: std::sync::Mutex<Option<server::ServerHandle>>,
    pub background: background::Background,
}

/// Open the library. A window-less web server that holds it hands it over, and
/// its port is returned so the browser tab can keep working against this app.
fn open_library(
    data_dir: Option<PathBuf>,
    allow_fake: bool,
) -> Result<(Core, Option<u16>), String> {
    let error = match Core::open(data_dir.clone(), allow_fake) {
        Ok(core) => return Ok((core, None)),
        Err(error) => error,
    };
    if error.code != "INSTANCE_BUSY" {
        return Err(error.message);
    }
    let data = owner::data_dir(data_dir.clone()).map_err(|e| e.message)?;
    let reply = owner::ask(&data, owner::Request::Yield).unwrap_or_default();
    let Some(port) = reply.yielded_port else {
        return Err(match reply.refused {
            Some(reason) => format!(
                "The Marquee web server has the library and {reason}. Finish that, then open the app again."
            ),
            None => "Another Marquee process has the library, such as a game started from the command line. Close it, then open the app again.".into(),
        });
    };
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        match Core::open(data_dir.clone(), allow_fake) {
            Ok(core) => return Ok((core, Some(port))),
            Err(error) if error.code == "INSTANCE_BUSY" => {}
            Err(error) => return Err(error.message),
        }
    }
    Err("The Marquee web server did not release the library.".into())
}

/// UI files for the browser: the bundled assets in a release build, or the built
/// `apps/desktop/dist` folder when running from the source tree.
fn web_assets(handle: tauri::AppHandle) -> Assets {
    let dist = std::env::current_exe().ok().and_then(|exe| {
        exe.ancestors()
            .map(|dir| dir.join("apps/desktop/dist"))
            .find(|dir| dir.join("index.html").is_file())
    });
    let from_dir = dist.map(server::dir_assets);
    Arc::new(move |rel: &str| {
        handle
            .asset_resolver()
            .get(rel.to_string())
            .map(|asset| (asset.bytes, asset.mime_type))
            .or_else(|| from_dir.as_ref().and_then(|dir| dir(rel)))
    })
}

fn ensure_web_url(
    core: &Arc<Core>,
    url: &std::sync::Mutex<Option<String>>,
    app: &tauri::AppHandle,
) -> marquee_core::error::Result<String> {
    let mut url = url.lock().unwrap_or_else(|e| e.into_inner());
    if url.is_none() {
        *url = Some(server::start(Arc::clone(core), Some(web_assets(app.clone())), None)?.url());
    }
    Ok(url.as_ref().expect("web server initialized").clone())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // This must happen before GTK opens a display or starts a WebKit process.
    #[cfg(target_os = "linux")]
    {
        let requested = std::env::var("MARQUEE_RENDERER").ok();
        let disable = std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").ok();
        let shm = std::env::var("WEBKIT_DMABUF_RENDERER_FORCE_SHM").ok();
        let mode = marquee_core::desktop_rendering::select(
            requested.as_deref(),
            disable.as_deref(),
            shm.as_deref(),
            marquee_core::desktop_rendering::nvidia_wayland(),
        )
        .unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(2);
        });
        for (key, value) in mode.environment() {
            std::env::set_var(key, value);
        }
        eprintln!(
            "Marquee renderer: {} (MARQUEE_RENDERER=auto|gpu|shared-memory|software|x11)",
            mode.name()
        );
    }
    // The desktop's media controls and sound settings show this name, not the program's.
    #[cfg(target_os = "linux")]
    glib::set_application_name("Marquee");
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                // It may be hidden, with a game running or music playing.
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            if args.iter().any(|arg| arg == "--open-browser") {
                let app = app.clone();
                std::thread::spawn(move || {
                    if let Some(state) = app.try_state::<AppState>() {
                        if let Err(error) = ensure_web_url(&state.core, &state.web_url, &app)
                            .and_then(|url| server::open_browser(&url)) {
                            eprintln!("Could not open the browser: {}", error.message);
                        }
                    }
                });
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = std::env::var_os("MARQUEE_DATA_DIR").map(PathBuf::from);
            let allow_fake = std::env::var_os("MARQUEE_ALLOW_FAKE").is_some();
            let (core, taken_port) = match open_library(data_dir, allow_fake) {
                Ok(opened) => opened,
                Err(message) => {
                    // Without this the app would just never appear.
                    eprintln!("{message}");
                    let handle = app.handle().clone();
                    app.dialog()
                        .message(message)
                        .title("Marquee cannot open the library")
                        .kind(MessageDialogKind::Error)
                        .show(move |_| handle.exit(1));
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    return Ok(());
                }
            };
            let core = Arc::new(core);
            core.start_receipt_publisher();
            core.start_small_covers();
            core.devices_resume();

            // CLI preparations may share this library while using its instance-local
            // cache. Grant only artwork trees, never the whole data/home directory.
            for art in [
                core.paths.cache_dir.join("art"),
                core.paths.data_dir.join("cache/art"),
            ] {
                std::fs::create_dir_all(&art)?;
                app.asset_protocol_scope().allow_directory(art, true)?;
            }

            // The desktop app is standalone by default. Set MARQUEE_WEB=1 (or MARQUEE_PORT)
            // to also serve this same library to a browser; `marquee run web` runs the web
            // UI without the app.
            // A browser that was using this library keeps its address.
            let port = std::env::var("MARQUEE_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .or(taken_port);
            let open_requested = std::env::args().any(|arg| arg == "--open-browser");
            let web_wanted = open_requested || port.is_some()
                || std::env::var("MARQUEE_WEB").is_ok_and(|v| !matches!(v.as_str(), "" | "0"));
            let web_url = if web_wanted {
                match server::start(
                    Arc::clone(&core),
                    Some(web_assets(app.handle().clone())),
                    port,
                ) {
                    Ok(handle) => Some(handle.url()),
                    Err(err) => {
                        eprintln!("web access disabled: {err}");
                        None
                    }
                }
            } else {
                None
            };
            if open_requested {
                if let Some(url) = &web_url {
                    if let Err(err) = server::open_browser(url) {
                        eprintln!("Could not open the browser: {}. Use Settings → Local sharing → Open in browser to retry.", err.message);
                    }
                }
            }

            // `marquee run web` asks for the browser address here, and gets this
            // same backend. The full server starts only when it is asked for.
            let web_url = Arc::new(std::sync::Mutex::new(web_url));
            {
                let core_for_owner = Arc::downgrade(&core);
                let web_url = Arc::clone(&web_url);
                let app_handle = app.handle().clone();
                if let Err(err) = owner::listen(&core.paths.data_dir, move |request| {
                    if request != owner::Request::Web {
                        return owner::Reply {
                            refused: Some("is open in the desktop app".into()),
                            ..owner::Reply::default()
                        }
                        .into();
                    }
                    let result = core_for_owner.upgrade().map(|core| ensure_web_url(&core, &web_url, &app_handle));
                    owner::Reply {
                        url: result.as_ref().and_then(|result| result.as_ref().ok()).cloned(),
                        refused: result.and_then(|result| result.err()).map(|error| error.message),
                        ..owner::Reply::default()
                    }
                    .into()
                }) {
                    eprintln!("the web version cannot join this app: {err}");
                }
            }

            // Forward core events (from this window or from a browser tab) to the window.
            let hub = core.hub();
            let app_handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut after = hub.seq();
                loop {
                    let (seq, events) = hub.wait_after(after, Duration::from_secs(30));
                    after = seq;
                    for event in events {
                        if matches!(
                            &event,
                            marquee_core::model::CoreEvent::SessionEnded { .. }
                                | marquee_core::model::CoreEvent::SessionFailed { .. }
                        ) {
                            if let Some(window) = app_handle.get_webview_window("main") {
                                let _ = window.show();
                            }
                        }
                        let _ = app_handle.emit("core-event", event);
                    }
                }
            });

            // New games in watched download folders appear by themselves.
            let watcher = Arc::clone(&core);
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(10));
                if let Err(err) = watcher.check_downloads() {
                    eprintln!("download discovery: {err}");
                }
                std::thread::sleep(Duration::from_secs(110));
            });

            app.manage(AppState {
                core,
                web_url,
                music_server: std::sync::Mutex::new(None),
                background: background::Background::default(),
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if let Some(state) = window.app_handle().try_state::<AppState>() {
                    if background::game_running(&state.core) || state.background.playing() {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::core_call,
            commands::web_url,
            commands::open_web,
            commands::music_url,
            commands::music_playing,
            commands::media_url,
            commands::film_url
        ])
        .run(tauri::generate_context!())
        .expect("error while running Marquee");
}
