use serde::{Deserialize, Serialize};

/// Supported movie file extensions (lowercase without leading dot).
pub const SUPPORTED_EXTENSIONS: [&str; 3] = ["mp4", "avi", "mkv"];

/// A movie record stored in the local SQLite database.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Movie {
    pub id: i64,
    pub title: String,
    pub year: Option<i32>,
    pub file_name: String,
    pub file_path: String,
    pub directory_path: String,
    pub extension: String,
    pub file_size: i64,
    pub added_at: i64,
    pub thumbnail_path: Option<String>,
    pub watched: bool,
    pub notes: String,
}

/// A directory configured for automatic media scanning.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedDirectory {
    pub id: i64,
    pub path: String,
    pub added_at: i64,
    pub movie_count: i64,
}

/// Field used to sort the movie library.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortField {
    #[default]
    Name,
    AddedDate,
}

/// Sort ordering direction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    #[default]
    Asc,
    Desc,
}

/// Query parameters for fetching movies from SQLite.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MovieQuery {
    pub search: Option<String>,
    #[serde(default)]
    pub sort_by: SortField,
    #[serde(default)]
    pub sort_dir: SortDirection,
    pub extension_filter: Option<String>,
    pub watched_only: Option<bool>,
}

/// Summary returned after scanning watched directories.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub scanned_dirs: usize,
    pub total_found: usize,
    pub newly_added: usize,
    pub removed_missing: usize,
    pub thumbnails_generated: usize,
}
