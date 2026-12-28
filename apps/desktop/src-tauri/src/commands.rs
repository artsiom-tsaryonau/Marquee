use crate::AppState;
use marquee_core::api;
use marquee_core::error::{AppError, Result};
use serde_json::Value;
use std::sync::Arc;
use tauri::State;

/// Every UI action goes through the same `dispatch` the local web server uses.
#[tauri::command]
pub async fn core_call(
    state: State<'_, AppState>,
    cmd: String,
    args: Option<Value>,
) -> Result<Value> {
    let core = Arc::clone(&state.core);
    tauri::async_runtime::spawn_blocking(move || {
        api::dispatch(&core, &cmd, args.unwrap_or(Value::Null))
    })
    .await
    .map_err(|err| AppError::new("IO", err.to_string()))?
}

/// Address (with token) that opens this same library in a browser.
#[tauri::command]
pub fn web_url(state: State<'_, AppState>) -> Option<String> {
    state
        .web_url
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// A native user action starts the same library's web server and opens its
/// authenticated address without exposing credentials to the UI or clipboard.
#[tauri::command]
pub async fn open_web(state: State<'_, AppState>, app: tauri::AppHandle) -> Result<()> {
    let core = Arc::clone(&state.core);
    let url = Arc::clone(&state.web_url);
    tauri::async_runtime::spawn_blocking(move || {
        let url = super::ensure_web_url(&core, &url, &app)?;
        marquee_core::server::open_browser(&url)
    })
    .await
    .map_err(|error| AppError::new("WEB_BROWSER", error.to_string()))?
}

/// Lazily start a loopback media surface; URLs grant read access to one track.
#[tauri::command]
pub fn music_url(state: State<'_, AppState>, track_id: String) -> Result<String> {
    state.core.music_open(&track_id)?;
    let mut server = state.music_server.lock().unwrap_or_else(|e| e.into_inner());
    if server.is_none() {
        *server = Some(marquee_core::server::start_on(
            Arc::clone(&state.core),
            None,
            None,
            marquee_core::server::Surface::MediaOnly,
        )?);
    }
    Ok(server
        .as_ref()
        .expect("server initialized")
        .music_url(&track_id))
}

/// The page says when music starts and stops, so that closing the window can keep it.
#[tauri::command]
pub fn music_playing(state: State<'_, AppState>, app: tauri::AppHandle, playing: bool) {
    state.background.set(playing, &app);
}

#[tauri::command]
pub fn media_url(state: State<'_, AppState>, id: String) -> Result<String> {
    state.core.media_open(&id)?;
    let mut server = state.music_server.lock().unwrap_or_else(|e| e.into_inner());
    if server.is_none() {
        *server = Some(marquee_core::server::start_on(
            Arc::clone(&state.core),
            None,
            None,
            marquee_core::server::Surface::MediaOnly,
        )?);
    }
    Ok(server.as_ref().expect("server initialized").media_url(&id))
}

#[tauri::command]
pub fn film_url(state: State<'_, AppState>, id: String) -> Result<String> {
    state.core.film_ready(&id)?;
    let mut server = state.music_server.lock().unwrap_or_else(|e| e.into_inner());
    if server.is_none() {
        *server = Some(marquee_core::server::start_on(
            Arc::clone(&state.core),
            None,
            None,
            marquee_core::server::Surface::MediaOnly,
        )?);
    }
    Ok(server.as_ref().expect("server initialized").film_url(&id))
}
