/// Supported movie file extensions (lowercase without leading dot).
pub const SUPPORTED_EXTENSIONS: [&str; 3] = ["mp4", "avi", "mkv"];

/// A movie record stored in the local SQLite database.
#[derive(Debug, Clone)]
pub struct Movie {
    pub id: i64,
    pub title: String,
    pub year: Option<i32>,
    pub country: String,
    pub file_name: String,
    pub file_path: String,
    #[allow(dead_code)]
    pub directory_path: String,
    pub extension: String,
    pub file_size: i64,
    #[allow(dead_code)]
    pub added_at: i64,
    pub thumbnail_path: Option<String>,
    pub poster_path: Option<String>,
    pub tmdb_id: Option<String>,
    pub overview: String,
    pub watched: bool,
    pub notes: String,
    pub is_missing: bool,
}

/// A directory configured for automatic media scanning.
#[derive(Debug, Clone)]
pub struct WatchedDirectory {
    pub id: i64,
    pub path: String,
    #[allow(dead_code)]
    pub added_at: i64,
    pub movie_count: i64,
}

/// A user-defined movie collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub description: String,
    #[allow(dead_code)]
    pub created_at: i64,
    pub movie_count: i64,
}

/// A movie genre configured in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genre {
    pub id: i64,
    pub name: String,
}

/// A movie language configured in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub id: i64,
    pub name: String,
}

/// Field used to sort the movie library.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortField {
    #[default]
    Name,
    AddedDate,
}

/// Sort ordering direction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortDirection {
    #[default]
    Asc,
    Desc,
}

/// Query parameters for fetching movies from SQLite.
#[derive(Debug, Clone, Default)]
pub struct MovieQuery {
    pub search: Option<String>,
    pub sort_by: SortField,
    pub sort_dir: SortDirection,
    pub extension_filter: Option<String>,
    pub watched_only: Option<bool>,
    pub missing_only: Option<bool>,
}

/// Summary returned after scanning watched directories.
#[derive(Debug, Clone)]
pub struct ScanSummary {
    pub scanned_dirs: usize,
    pub total_found: usize,
    pub newly_added: usize,
    pub removed_missing: usize,
    pub thumbnails_generated: usize,
}
