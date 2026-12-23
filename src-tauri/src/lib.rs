mod db;
mod error;
mod models;
mod parser;
mod scanner;
mod thumbnail;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::mpsc;

use crate::db::Database;
use crate::error::AppError;
use crate::models::{Movie, MovieQuery, ScanSummary, WatchedDirectory};
use crate::scanner::{LibraryWatcher, scan_all_directories, spawn_watcher_loop};

struct AppState {
    db: Arc<Database>,
    thumbnails_dir: PathBuf,
    db_path: PathBuf,
    watcher: LibraryWatcher,
}

#[tauri::command]
async fn get_movies(state: State<'_, AppState>, query: MovieQuery) -> Result<Vec<Movie>, AppError> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.query_movies(&query))
        .await
        .map_err(|e| AppError::InvalidInput(format!("task failed: {e}")))?
}

#[tauri::command]
async fn list_directories(state: State<'_, AppState>) -> Result<Vec<WatchedDirectory>, AppError> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.list_directories())
        .await
        .map_err(|e| AppError::InvalidInput(format!("task failed: {e}")))?
}

#[tauri::command]
async fn add_directory(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<ScanSummary, AppError> {
    let db = Arc::clone(&state.db);
    let thumbs = state.thumbnails_dir.clone();

    let (dir_paths, summary) = tokio::task::spawn_blocking(move || -> Result<_, AppError> {
        db.add_directory(&path)?;
        let dirs: Vec<String> = db.list_directories()?.into_iter().map(|d| d.path).collect();
        let summary = scan_all_directories(&db, &thumbs)?;
        Ok((dirs, summary))
    })
    .await
    .map_err(|e| AppError::InvalidInput(format!("task failed: {e}")))??;

    state.watcher.sync_watches(&dir_paths);
    let _ = app.emit("library-updated", summary.clone());
    Ok(summary)
}

#[tauri::command]
async fn remove_directory(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), AppError> {
    let db = Arc::clone(&state.db);
    let dir_paths = tokio::task::spawn_blocking(move || -> Result<Vec<String>, AppError> {
        db.remove_directory(id)?;
        Ok(db.list_directories()?.into_iter().map(|d| d.path).collect())
    })
    .await
    .map_err(|e| AppError::InvalidInput(format!("task failed: {e}")))??;

    state.watcher.sync_watches(&dir_paths);
    let _ = app.emit("library-updated", ());
    Ok(())
}

#[tauri::command]
async fn scan_library(app: AppHandle, state: State<'_, AppState>) -> Result<ScanSummary, AppError> {
    let db = Arc::clone(&state.db);
    let thumbs = state.thumbnails_dir.clone();
    let summary = tokio::task::spawn_blocking(move || scan_all_directories(&db, &thumbs))
        .await
        .map_err(|e| AppError::InvalidInput(format!("task failed: {e}")))??;

    let _ = app.emit("library-updated", summary.clone());
    Ok(summary)
}

#[tauri::command]
async fn set_movie_watched(
    state: State<'_, AppState>,
    movie_id: i64,
    watched: bool,
) -> Result<(), AppError> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.set_watched(movie_id, watched))
        .await
        .map_err(|e| AppError::InvalidInput(format!("task failed: {e}")))?
}

#[tauri::command]
async fn update_movie_details(
    state: State<'_, AppState>,
    movie_id: i64,
    title: String,
    year: Option<i32>,
    notes: String,
) -> Result<(), AppError> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.update_movie_details(movie_id, &title, year, &notes))
        .await
        .map_err(|e| AppError::InvalidInput(format!("task failed: {e}")))?
}

#[tauri::command]
fn get_app_data_path(state: State<'_, AppState>) -> String {
    state.db_path.to_string_lossy().into_owned()
}

/// Starts the Tauri desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            let db_path = app_data_dir.join("movies.db");
            let thumbnails_dir = app_data_dir.join("thumbnails");

            let db = Arc::new(Database::open(&db_path)?);
            let (tx, rx) = mpsc::channel(16);
            let watcher = LibraryWatcher::new(tx)?;

            let initial_dirs: Vec<String> = db
                .list_directories()?
                .into_iter()
                .map(|d| d.path)
                .collect();
            watcher.sync_watches(&initial_dirs);

            spawn_watcher_loop(
                app.handle().clone(),
                Arc::clone(&db),
                thumbnails_dir.clone(),
                rx,
            );

            // Run an automatic background scan on startup.
            let startup_db = Arc::clone(&db);
            let startup_thumbs = thumbnails_dir.clone();
            let startup_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(Ok(summary)) = tokio::task::spawn_blocking(move || {
                    scan_all_directories(&startup_db, &startup_thumbs)
                })
                .await
                {
                    let _ = startup_app.emit("library-updated", summary);
                }
            });

            app.manage(AppState {
                db,
                thumbnails_dir,
                db_path,
                watcher,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_movies,
            list_directories,
            add_directory,
            remove_directory,
            scan_library,
            set_movie_watched,
            update_movie_details,
            get_app_data_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
