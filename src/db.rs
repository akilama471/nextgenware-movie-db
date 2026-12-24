use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::AppError;
use crate::models::{
    Collection, Genre, Language, Movie, MovieQuery, SortDirection, SortField, WatchedDirectory,
};

const PREDEFINED_GENRES: [&str; 18] = [
    "Action",
    "Adventure",
    "Animation",
    "Comedy",
    "Crime",
    "Documentary",
    "Drama",
    "Family",
    "Fantasy",
    "History",
    "Horror",
    "Music",
    "Mystery",
    "Romance",
    "Science Fiction",
    "Thriller",
    "War",
    "Western",
];

const PREDEFINED_LANGUAGES: [&str; 17] = [
    "English",
    "Sinhala",
    "Tamil",
    "Hindi",
    "Spanish",
    "French",
    "German",
    "Italian",
    "Japanese",
    "Korean",
    "Chinese",
    "Arabic",
    "Portuguese",
    "Russian",
    "Thai",
    "Malayalam",
    "Telugu",
];

/// Scanned media metadata ready to be persisted into SQLite.
#[derive(Debug, Clone)]
pub struct ScannedMedia {
    pub title: String,
    pub year: Option<i32>,
    pub file_name: String,
    pub file_path: String,
    pub directory_path: String,
    pub extension: String,
    pub file_size: i64,
    pub added_at: i64,
}

/// Metadata for an individually added movie file.
#[derive(Debug, Clone)]
pub struct IndividualMovieInput {
    pub title: String,
    pub year: Option<i32>,
    pub country: String,
    pub tmdb_id: Option<String>,
    pub overview: String,
    pub file_name: String,
    pub file_path: String,
    pub directory_path: String,
    pub extension: String,
    pub file_size: i64,
    pub added_at: i64,
}

/// Thread-safe SQLite database wrapper for the movie library.
pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    /// Opens or creates the SQLite database at `db_path` and runs schema migrations.
    pub fn open(db_path: &Path) -> Result<Self, AppError> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        Ok(db)
    }

    #[cfg(test)]
    pub(crate) fn open_in_memory() -> Result<Self, AppError> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), AppError> {
        let conn = self.lock_conn();
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS watched_directories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                added_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS movies (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL,
                year INTEGER,
                country TEXT NOT NULL DEFAULT '',
                file_name TEXT NOT NULL,
                file_path TEXT NOT NULL UNIQUE,
                directory_path TEXT NOT NULL,
                extension TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                added_at INTEGER NOT NULL,
                thumbnail_path TEXT,
                poster_path TEXT,
                tmdb_id TEXT,
                overview TEXT NOT NULL DEFAULT '',
                watched INTEGER NOT NULL DEFAULT 0,
                notes TEXT NOT NULL DEFAULT '',
                is_missing INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_movies_title ON movies(title COLLATE NOCASE);
            CREATE INDEX IF NOT EXISTS idx_movies_added_at ON movies(added_at);
            CREATE INDEX IF NOT EXISTS idx_movies_dir ON movies(directory_path);

            CREATE TABLE IF NOT EXISTS collections (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE COLLATE NOCASE,
                description TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS movie_collections (
                movie_id INTEGER NOT NULL REFERENCES movies(id) ON DELETE CASCADE,
                collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
                PRIMARY KEY (movie_id, collection_id)
            );

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS genres (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE COLLATE NOCASE
            );

            CREATE TABLE IF NOT EXISTS languages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE COLLATE NOCASE
            );
            ",
        )?;

        Self::ensure_column_exists(&conn, "movies", "country", "TEXT NOT NULL DEFAULT ''")?;
        Self::ensure_column_exists(&conn, "movies", "poster_path", "TEXT")?;
        Self::ensure_column_exists(&conn, "movies", "tmdb_id", "TEXT")?;
        Self::ensure_column_exists(&conn, "movies", "overview", "TEXT NOT NULL DEFAULT ''")?;
        Self::ensure_column_exists(&conn, "movies", "is_missing", "INTEGER NOT NULL DEFAULT 0")?;
        conn.execute(
            "UPDATE movies SET tmdb_id = 'movie/' || CAST(tmdb_id AS TEXT)
             WHERE tmdb_id IS NOT NULL AND typeof(tmdb_id) = 'integer'",
            [],
        )?;

        Self::seed_predefined_list(&conn, "genres", "genres_seeded", &PREDEFINED_GENRES)?;
        Self::seed_predefined_list(&conn, "languages", "languages_seeded", &PREDEFINED_LANGUAGES)?;
        Ok(())
    }

    fn seed_predefined_list(
        conn: &Connection,
        table: &str,
        flag_key: &str,
        defaults: &[&str],
    ) -> Result<(), AppError> {
        let already_seeded: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![flag_key],
                |row| row.get(0),
            )
            .optional()?;
        if already_seeded.is_some() {
            return Ok(());
        }

        let insert_sql = format!("INSERT OR IGNORE INTO {table} (name) VALUES (?1)");
        for item in defaults {
            conn.execute(&insert_sql, params![item])?;
        }
        conn.execute(
            "INSERT OR IGNORE INTO app_settings (key, value) VALUES (?1, '1')",
            params![flag_key],
        )?;
        Ok(())
    }

    fn ensure_column_exists(
        conn: &Connection,
        table: &str,
        column: &str,
        definition: &str,
    ) -> Result<(), AppError> {
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let exists = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .any(|name| name.eq_ignore_ascii_case(column));
        if !exists {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
                [],
            )?;
        }
        Ok(())
    }

    fn lock_conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Lists all configured watched directories along with their movie counts.
    pub fn list_directories(&self) -> Result<Vec<WatchedDirectory>, AppError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "
            SELECT d.id, d.path, d.added_at, COUNT(m.id) AS movie_count
            FROM watched_directories d
            LEFT JOIN movies m ON m.directory_path = d.path
            GROUP BY d.id
            ORDER BY d.added_at DESC
            ",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(WatchedDirectory {
                id: row.get(0)?,
                path: row.get(1)?,
                added_at: row.get(2)?,
                movie_count: row.get(3)?,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    /// Adds a watched directory (or returns the existing one if already present).
    pub fn add_directory(&self, path: &str) -> Result<WatchedDirectory, AppError> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err(AppError::InvalidInput("directory path cannot be empty".into()));
        }

        let now = current_unix_timestamp();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT OR IGNORE INTO watched_directories (path, added_at) VALUES (?1, ?2)",
            params![trimmed, now],
        )?;

        let dir = conn.query_row(
            "
            SELECT d.id, d.path, d.added_at, COUNT(m.id) AS movie_count
            FROM watched_directories d
            LEFT JOIN movies m ON m.directory_path = d.path
            WHERE d.path = ?1
            GROUP BY d.id
            ",
            params![trimmed],
            |row| {
                Ok(WatchedDirectory {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    added_at: row.get(2)?,
                    movie_count: row.get(3)?,
                })
            },
        )?;
        Ok(dir)
    }

    /// Removes a watched directory and all movies indexed from it.
    pub fn remove_directory(&self, id: i64) -> Result<(), AppError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        let path: Option<String> = tx
            .query_row(
                "SELECT path FROM watched_directories WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;

        if let Some(dir_path) = path {
            tx.execute(
                "DELETE FROM movies WHERE directory_path = ?1",
                params![dir_path],
            )?;
            tx.execute("DELETE FROM watched_directories WHERE id = ?1", params![id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Reconciles scanned media files for `dir_path` with the database.
    /// Returns `(newly_added, removed_missing)`.
    pub fn upsert_scanned_movies(
        &self,
        dir_path: &str,
        found: &[ScannedMedia],
    ) -> Result<(usize, usize), AppError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;

        let mut existing_paths: HashSet<String> = HashSet::new();
        let mut already_missing: HashSet<String> = HashSet::new();
        {
            let mut stmt =
                tx.prepare("SELECT file_path, is_missing FROM movies WHERE directory_path = ?1")?;
            let rows = stmt.query_map(params![dir_path], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i32>(1)? != 0))
            })?;
            for row in rows {
                let (path, is_missing) = row?;
                existing_paths.insert(path.clone());
                if is_missing {
                    already_missing.insert(path);
                }
            }
        }

        let found_paths: HashSet<&str> = found.iter().map(|m| m.file_path.as_str()).collect();
        let mut newly_missing = 0usize;
        for old_path in &existing_paths {
            if !found_paths.contains(old_path.as_str()) {
                if !already_missing.contains(old_path) {
                    newly_missing += 1;
                }
                tx.execute(
                    "UPDATE movies SET is_missing = 1 WHERE file_path = ?1",
                    params![old_path],
                )?;
            }
        }

        let mut newly_added = 0usize;
        {
            let mut insert_stmt = tx.prepare(
                "
                INSERT INTO movies (
                    title, year, file_name, file_path, directory_path,
                    extension, file_size, added_at, is_missing
                )
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)
                ON CONFLICT(file_path) DO UPDATE SET
                    file_size = excluded.file_size,
                    directory_path = excluded.directory_path,
                    is_missing = 0
                ",
            )?;

            for item in found {
                if !existing_paths.contains(&item.file_path) {
                    newly_added += 1;
                }
                insert_stmt.execute(params![
                    item.title,
                    item.year,
                    item.file_name,
                    item.file_path,
                    item.directory_path,
                    item.extension,
                    item.file_size,
                    item.added_at,
                ])?;
            }
        }

        tx.commit()?;
        Ok((newly_added, newly_missing))
    }

    /// Queries movies matching the search, filter, and sort criteria.
    pub fn query_movies(&self, query: &MovieQuery) -> Result<Vec<Movie>, AppError> {
        let conn = self.lock_conn();
        let mut sql = String::from(
            "SELECT id, title, year, country, file_name, file_path, directory_path,
                    extension, file_size, added_at, thumbnail_path, poster_path,
                    tmdb_id, overview, watched, notes, is_missing
             FROM movies
             WHERE 1 = 1",
        );

        let mut bind_values: Vec<rusqlite::types::Value> = Vec::new();

        if let Some(search) = query.search.as_deref().map(str::trim)
            && !search.is_empty()
        {
            let pattern = format!("%{}%", escape_like(search));
            sql.push_str(
                " AND (title LIKE ? ESCAPE '\\' OR file_name LIKE ? ESCAPE '\\' OR country LIKE ? ESCAPE '\\')",
            );
            bind_values.push(rusqlite::types::Value::Text(pattern.clone()));
            bind_values.push(rusqlite::types::Value::Text(pattern.clone()));
            bind_values.push(rusqlite::types::Value::Text(pattern));
        }

        if let Some(ext) = query.extension_filter.as_deref().map(str::trim)
            && !ext.is_empty()
            && !ext.eq_ignore_ascii_case("all")
        {
            sql.push_str(" AND LOWER(extension) = LOWER(?)");
            bind_values.push(rusqlite::types::Value::Text(ext.to_string()));
        }

        if query.watched_only == Some(true) {
            sql.push_str(" AND watched = 1");
        }

        if query.missing_only == Some(true) {
            sql.push_str(" AND is_missing = 1");
        }

        let order_clause = match (query.sort_by, query.sort_dir) {
            (SortField::Name, SortDirection::Asc) => " ORDER BY title COLLATE NOCASE ASC, id ASC",
            (SortField::Name, SortDirection::Desc) => {
                " ORDER BY title COLLATE NOCASE DESC, id DESC"
            }
            (SortField::AddedDate, SortDirection::Asc) => {
                " ORDER BY added_at ASC, title COLLATE NOCASE ASC"
            }
            (SortField::AddedDate, SortDirection::Desc) => {
                " ORDER BY added_at DESC, title COLLATE NOCASE ASC"
            }
        };
        sql.push_str(order_clause);

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind_values), map_movie_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    /// Returns movies that do not yet have a cached thumbnail file.
    pub fn list_movies_missing_thumbnails(&self) -> Result<Vec<(i64, String)>, AppError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, file_path FROM movies WHERE thumbnail_path IS NULL OR thumbnail_path = ''",
        )?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    /// Stores the generated thumbnail path for a movie.
    pub fn update_thumbnail_path(&self, movie_id: i64, thumb_path: &str) -> Result<(), AppError> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE movies SET thumbnail_path = ?1 WHERE id = ?2",
            params![thumb_path, movie_id],
        )?;
        Ok(())
    }

    /// Updates the watched flag for a movie.
    pub fn set_watched(&self, movie_id: i64, watched: bool) -> Result<(), AppError> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE movies SET watched = ?1 WHERE id = ?2",
            params![i32::from(watched), movie_id],
        )?;
        Ok(())
    }

    /// Returns movies that have a `tmdb_id` set (`tmdb_id IS NOT NULL AND TRIM(tmdb_id) != ''`).
    pub fn list_movies_with_tmdb_id(&self) -> Result<Vec<(i64, String)>, AppError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, tmdb_id FROM movies WHERE tmdb_id IS NOT NULL AND TRIM(tmdb_id) != ''",
        )?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    /// Saves matched TMDB metadata (ID, title, year, country, overview, cached poster) for a movie.
    #[allow(clippy::too_many_arguments)]
    pub fn update_tmdb_match(
        &self,
        movie_id: i64,
        tmdb_id: Option<&str>,
        title: Option<&str>,
        year: Option<i32>,
        country: Option<&str>,
        overview: &str,
        poster_path: Option<&str>,
    ) -> Result<(), AppError> {
        let conn = self.lock_conn();
        let clean_country = country.map(str::trim).filter(|c| !c.is_empty());
        if let Some(new_title) = title.map(str::trim).filter(|t| !t.is_empty()) {
            conn.execute(
                "UPDATE movies
                 SET tmdb_id = ?1,
                     title = ?2,
                     year = COALESCE(?3, year),
                     country = CASE WHEN country = '' THEN COALESCE(?4, '') ELSE country END,
                     overview = ?5,
                     poster_path = COALESCE(?6, poster_path)
                 WHERE id = ?7",
                params![tmdb_id, new_title, year, clean_country, overview, poster_path, movie_id],
            )?;
        } else {
            conn.execute(
                "UPDATE movies
                 SET tmdb_id = ?1,
                     year = COALESCE(?2, year),
                     country = CASE WHEN country = '' THEN COALESCE(?3, '') ELSE country END,
                     overview = ?4,
                     poster_path = COALESCE(?5, poster_path)
                 WHERE id = ?6",
                params![tmdb_id, year, clean_country, overview, poster_path, movie_id],
            )?;
        }
        Ok(())
    }

    /// Updates editable metadata (title, year, country, notes) for a movie.
    pub fn update_movie_details(
        &self,
        movie_id: i64,
        title: &str,
        year: Option<i32>,
        country: &str,
        notes: &str,
    ) -> Result<(), AppError> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(AppError::InvalidInput("movie title cannot be empty".into()));
        }
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE movies SET title = ?1, year = ?2, country = ?3, notes = ?4 WHERE id = ?5",
            params![trimmed, year, country.trim(), notes, movie_id],
        )?;
        Ok(())
    }

    /// Inserts or updates a single movie added directly by the user and returns its row ID.
    pub fn add_individual_movie(&self, input: &IndividualMovieInput) -> Result<i64, AppError> {
        let trimmed_title = input.title.trim();
        if trimmed_title.is_empty() {
            return Err(AppError::InvalidInput("movie title cannot be empty".into()));
        }
        let clean_tmdb_id = input
            .tmdb_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let conn = self.lock_conn();
        conn.execute(
            "
            INSERT INTO movies (
                title, year, country, tmdb_id, overview, file_name, file_path, directory_path,
                extension, file_size, added_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            ON CONFLICT(file_path) DO UPDATE SET
                title = excluded.title,
                year = excluded.year,
                country = excluded.country,
                tmdb_id = COALESCE(excluded.tmdb_id, tmdb_id),
                overview = CASE WHEN excluded.overview != '' THEN excluded.overview ELSE overview END,
                file_size = excluded.file_size,
                directory_path = excluded.directory_path
            ",
            params![
                trimmed_title,
                input.year,
                input.country.trim(),
                clean_tmdb_id,
                input.overview.trim(),
                input.file_name,
                input.file_path,
                input.directory_path,
                input.extension,
                input.file_size,
                input.added_at,
            ],
        )?;
        let id: i64 = conn.query_row(
            "SELECT id FROM movies WHERE file_path = ?1",
            params![input.file_path],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    /// Returns `(id, file_path, is_missing)` for every movie in the database.
    pub fn list_all_movie_paths(&self) -> Result<Vec<(i64, String, bool)>, AppError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare("SELECT id, file_path, is_missing FROM movies")?;
        let rows = stmt.query_map([], |row| {
            let missing_int: i32 = row.get(2)?;
            Ok((row.get(0)?, row.get(1)?, missing_int != 0))
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    /// Batch-updates `is_missing` flags for movies whose existence status changed.
    pub fn update_missing_statuses(&self, updates: &[(i64, bool)]) -> Result<(), AppError> {
        if updates.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare("UPDATE movies SET is_missing = ?1 WHERE id = ?2")?;
            for &(movie_id, is_missing) in updates {
                stmt.execute(params![i32::from(is_missing), movie_id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes a single movie record from the database.
    pub fn delete_movie(&self, movie_id: i64) -> Result<(), AppError> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM movies WHERE id = ?1", params![movie_id])?;
        Ok(())
    }

    /// Removes all movies currently marked as missing and returns the count removed.
    pub fn remove_missing_movies(&self) -> Result<usize, AppError> {
        let conn = self.lock_conn();
        let removed = conn.execute("DELETE FROM movies WHERE is_missing = 1", [])?;
        Ok(removed)
    }

    /// Lists all user-defined collections ordered by name, along with their movie counts.
    pub fn list_collections(&self) -> Result<Vec<Collection>, AppError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "
            SELECT c.id, c.name, c.description, c.created_at, COUNT(mc.movie_id) AS movie_count
            FROM collections c
            LEFT JOIN movie_collections mc ON mc.collection_id = c.id
            GROUP BY c.id
            ORDER BY c.name COLLATE NOCASE ASC
            ",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Collection {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                created_at: row.get(3)?,
                movie_count: row.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    /// Creates a new movie collection.
    pub fn create_collection(&self, name: &str) -> Result<Collection, AppError> {
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err(AppError::InvalidInput(
                "collection name cannot be empty".into(),
            ));
        }
        let now = current_unix_timestamp();
        let conn = self.lock_conn();

        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM collections WHERE name = ?1 COLLATE NOCASE)",
                params![trimmed_name],
                |row| row.get(0),
            )?;
        if exists {
            return Err(AppError::InvalidInput(format!(
                "collection \"{trimmed_name}\" already exists"
            )));
        }

        conn.execute(
            "INSERT INTO collections (name, description, created_at) VALUES (?1, '', ?2)",
            params![trimmed_name, now],
        )?;
        let id = conn.last_insert_rowid();
        Ok(Collection {
            id,
            name: trimmed_name.to_string(),
            description: String::new(),
            created_at: now,
            movie_count: 0,
        })
    }

    /// Updates an existing collection's name.
    pub fn update_collection(&self, id: i64, name: &str) -> Result<(), AppError> {
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err(AppError::InvalidInput(
                "collection name cannot be empty".into(),
            ));
        }
        let conn = self.lock_conn();

        let conflict: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM collections WHERE name = ?1 COLLATE NOCASE AND id != ?2)",
            params![trimmed_name, id],
            |row| row.get(0),
        )?;
        if conflict {
            return Err(AppError::InvalidInput(format!(
                "collection \"{trimmed_name}\" already exists"
            )));
        }

        let affected = conn.execute(
            "UPDATE collections SET name = ?1 WHERE id = ?2",
            params![trimmed_name, id],
        )?;
        if affected == 0 {
            return Err(AppError::InvalidInput("collection not found".into()));
        }
        Ok(())
    }

    /// Deletes a collection by ID.
    pub fn delete_collection(&self, id: i64) -> Result<(), AppError> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM collections WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Retrieves a stored application setting by key.
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, AppError> {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(AppError::from)
    }

    /// Sets or clears an application setting. Empty values remove the key.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), AppError> {
        let trimmed = value.trim();
        let conn = self.lock_conn();
        if trimmed.is_empty() {
            conn.execute("DELETE FROM app_settings WHERE key = ?1", params![key])?;
        } else {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, trimmed],
            )?;
        }
        Ok(())
    }

    /// Returns the configured TMDB API key, if any.
    pub fn get_tmdb_api_key(&self) -> Result<Option<String>, AppError> {
        self.get_setting("tmdb_api_key")
    }

    /// Saves or clears the TMDB API key.
    pub fn set_tmdb_api_key(&self, api_key: &str) -> Result<(), AppError> {
        self.set_setting("tmdb_api_key", api_key)
    }

    /// Lists all configured genres ordered by name.
    pub fn list_genres(&self) -> Result<Vec<Genre>, AppError> {
        self.list_named_rows("genres", |id, name| Genre { id, name })
    }

    /// Creates a new genre.
    pub fn create_genre(&self, name: &str) -> Result<Genre, AppError> {
        let (id, trimmed) = self.create_named_row("genres", "genre", name)?;
        Ok(Genre { id, name: trimmed })
    }

    /// Updates an existing genre's name.
    pub fn update_genre(&self, id: i64, name: &str) -> Result<(), AppError> {
        self.update_named_row("genres", "genre", id, name)
    }

    /// Deletes a genre by ID.
    pub fn delete_genre(&self, id: i64) -> Result<(), AppError> {
        self.delete_named_row("genres", id)
    }

    /// Lists all configured languages ordered by name.
    pub fn list_languages(&self) -> Result<Vec<Language>, AppError> {
        self.list_named_rows("languages", |id, name| Language { id, name })
    }

    /// Creates a new language.
    pub fn create_language(&self, name: &str) -> Result<Language, AppError> {
        let (id, trimmed) = self.create_named_row("languages", "language", name)?;
        Ok(Language { id, name: trimmed })
    }

    /// Updates an existing language's name.
    pub fn update_language(&self, id: i64, name: &str) -> Result<(), AppError> {
        self.update_named_row("languages", "language", id, name)
    }

    /// Deletes a language by ID.
    pub fn delete_language(&self, id: i64) -> Result<(), AppError> {
        self.delete_named_row("languages", id)
    }

    fn list_named_rows<T>(
        &self,
        table: &str,
        map_fn: impl Fn(i64, String) -> T,
    ) -> Result<Vec<T>, AppError> {
        let conn = self.lock_conn();
        let sql = format!("SELECT id, name FROM {table} ORDER BY name COLLATE NOCASE ASC");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            let id: i64 = row.get(0)?;
            let name: String = row.get(1)?;
            Ok(map_fn(id, name))
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    fn create_named_row(
        &self,
        table: &str,
        entity_label: &str,
        name: &str,
    ) -> Result<(i64, String), AppError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::InvalidInput(format!(
                "{entity_label} name cannot be empty"
            )));
        }
        let conn = self.lock_conn();
        let exists_sql = format!(
            "SELECT EXISTS(SELECT 1 FROM {table} WHERE name = ?1 COLLATE NOCASE)"
        );
        let exists: bool = conn.query_row(&exists_sql, params![trimmed], |row| row.get(0))?;
        if exists {
            return Err(AppError::InvalidInput(format!(
                "{entity_label} \"{trimmed}\" already exists"
            )));
        }
        let insert_sql = format!("INSERT INTO {table} (name) VALUES (?1)");
        conn.execute(&insert_sql, params![trimmed])?;
        Ok((conn.last_insert_rowid(), trimmed.to_string()))
    }

    fn update_named_row(
        &self,
        table: &str,
        entity_label: &str,
        id: i64,
        name: &str,
    ) -> Result<(), AppError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::InvalidInput(format!(
                "{entity_label} name cannot be empty"
            )));
        }
        let conn = self.lock_conn();
        let conflict_sql = format!(
            "SELECT EXISTS(SELECT 1 FROM {table} WHERE name = ?1 COLLATE NOCASE AND id != ?2)"
        );
        let conflict: bool =
            conn.query_row(&conflict_sql, params![trimmed, id], |row| row.get(0))?;
        if conflict {
            return Err(AppError::InvalidInput(format!(
                "{entity_label} \"{trimmed}\" already exists"
            )));
        }
        let update_sql = format!("UPDATE {table} SET name = ?1 WHERE id = ?2");
        let affected = conn.execute(&update_sql, params![trimmed, id])?;
        if affected == 0 {
            return Err(AppError::InvalidInput(format!("{entity_label} not found")));
        }
        Ok(())
    }

    fn delete_named_row(&self, table: &str, id: i64) -> Result<(), AppError> {
        let conn = self.lock_conn();
        let delete_sql = format!("DELETE FROM {table} WHERE id = ?1");
        conn.execute(&delete_sql, params![id])?;
        Ok(())
    }
}

fn map_movie_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Movie> {
    let watched_int: i32 = row.get(14)?;
    let missing_int: i32 = row.get(16)?;
    let tmdb_id = match row.get::<_, Option<rusqlite::types::Value>>(12)? {
        Some(rusqlite::types::Value::Text(s)) if !s.trim().is_empty() => Some(s),
        Some(rusqlite::types::Value::Integer(n)) => Some(format!("movie/{n}")),
        _ => None,
    };
    Ok(Movie {
        id: row.get(0)?,
        title: row.get(1)?,
        year: row.get(2)?,
        country: row.get(3)?,
        file_name: row.get(4)?,
        file_path: row.get(5)?,
        directory_path: row.get(6)?,
        extension: row.get(7)?,
        file_size: row.get(8)?,
        added_at: row.get(9)?,
        thumbnail_path: row.get(10)?,
        poster_path: row.get(11)?,
        tmdb_id,
        overview: row.get(13)?,
        watched: watched_int != 0,
        notes: row.get(15)?,
        is_missing: missing_int != 0,
    })
}

fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

fn current_unix_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_media(name: &str, added_at: i64) -> ScannedMedia {
        ScannedMedia {
            title: name.to_string(),
            year: Some(2020),
            file_name: format!("{name}.mp4"),
            file_path: format!("C:/Movies/{name}.mp4"),
            directory_path: "C:/Movies".to_string(),
            extension: "mp4".to_string(),
            file_size: 1_024_000,
            added_at,
        }
    }

    #[test]
    fn directory_and_movie_crud_works() {
        let db = Database::open_in_memory().unwrap();
        let dir = db.add_directory("C:/Movies").unwrap();
        assert_eq!(dir.path, "C:/Movies");

        let (added, removed) = db
            .upsert_scanned_movies(
                "C:/Movies",
                &[sample_media("Zebra", 100), sample_media("Alpha", 200)],
            )
            .unwrap();
        assert_eq!((added, removed), (2, 0));

        let by_name_asc = db
            .query_movies(&MovieQuery {
                sort_by: SortField::Name,
                sort_dir: SortDirection::Asc,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(by_name_asc[0].title, "Alpha");
        assert_eq!(by_name_asc[1].title, "Zebra");

        let by_date_desc = db
            .query_movies(&MovieQuery {
                sort_by: SortField::AddedDate,
                sort_dir: SortDirection::Desc,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(by_date_desc[0].title, "Alpha");

        let filtered = db
            .query_movies(&MovieQuery {
                search: Some("zeb".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title, "Zebra");

        let (added2, missing2) = db
            .upsert_scanned_movies("C:/Movies", &[sample_media("Alpha", 200)])
            .unwrap();
        assert_eq!((added2, missing2), (0, 1));

        let missing_movies = db
            .query_movies(&MovieQuery {
                missing_only: Some(true),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(missing_movies.len(), 1);
        assert_eq!(missing_movies[0].title, "Zebra");
        assert!(missing_movies[0].is_missing);

        assert_eq!(db.remove_missing_movies().unwrap(), 1);
        assert_eq!(db.query_movies(&MovieQuery::default()).unwrap().len(), 1);
    }

    #[test]
    fn missing_status_updates_and_delete_work() {
        let db = Database::open_in_memory().unwrap();
        let id = db
            .add_individual_movie(&IndividualMovieInput {
                title: "Dune".to_string(),
                year: Some(2021),
                country: String::new(),
                tmdb_id: None,
                overview: String::new(),
                file_name: "Dune.mkv".to_string(),
                file_path: "E:/Movies/Dune.mkv".to_string(),
                directory_path: "E:/Movies".to_string(),
                extension: "mkv".to_string(),
                file_size: 4_000_000,
                added_at: 1_700_000_000,
            })
            .unwrap();

        assert_eq!(
            db.list_all_movie_paths().unwrap(),
            vec![(id, "E:/Movies/Dune.mkv".to_string(), false)]
        );

        db.update_missing_statuses(&[(id, true)]).unwrap();
        let missing = db
            .query_movies(&MovieQuery {
                missing_only: Some(true),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(missing.len(), 1);
        assert!(missing[0].is_missing);

        db.delete_movie(id).unwrap();
        assert!(db.query_movies(&MovieQuery::default()).unwrap().is_empty());
    }

    #[test]
    fn individual_movie_and_country_migration_works() {
        let db = Database::open_in_memory().unwrap();
        let id = db
            .add_individual_movie(&IndividualMovieInput {
                title: "Parasite".to_string(),
                year: Some(2019),
                country: "South Korea".to_string(),
                tmdb_id: None,
                overview: String::new(),
                file_name: "Parasite.2019.mkv".to_string(),
                file_path: "D:/Standalone/Parasite.2019.mkv".to_string(),
                directory_path: "D:/Standalone".to_string(),
                extension: "mkv".to_string(),
                file_size: 2_500_000,
                added_at: 1_700_000_000,
            })
            .unwrap();
        assert!(id > 0);

        let movies = db
            .query_movies(&MovieQuery {
                search: Some("Korea".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(movies.len(), 1);
        assert_eq!(movies[0].country, "South Korea");
        assert_eq!(movies[0].year, Some(2019));

        db.update_movie_details(id, "Parasite", Some(2019), "Korea", "Best Picture")
            .unwrap();
        let updated = db.query_movies(&MovieQuery::default()).unwrap();
        assert_eq!(updated[0].country, "Korea");
        assert_eq!(updated[0].notes, "Best Picture");

        assert!(db.list_movies_with_tmdb_id().unwrap().is_empty());
        db.update_tmdb_match(
            id,
            Some("movie/496243"),
            Some("Parasite"),
            Some(2019),
            Some("KR"),
            "Overview",
            None,
        )
        .unwrap();
        let with_tmdb = db.list_movies_with_tmdb_id().unwrap();
        assert_eq!(with_tmdb, vec![(id, "movie/496243".to_string())]);
    }

    #[test]
    fn collection_crud_and_tmdb_api_key_settings_work() {
        let db = Database::open_in_memory().unwrap();

        // Initially empty
        assert!(db.list_collections().unwrap().is_empty());
        assert_eq!(db.get_tmdb_api_key().unwrap(), None);

        // Create collections
        let sci_fi = db.create_collection("Sci-Fi").unwrap();
        assert_eq!(sci_fi.name, "Sci-Fi");

        // Duplicate name (case-insensitive) fails
        assert!(db.create_collection("sci-fi").is_err());
        // Empty name fails
        assert!(db.create_collection("   ").is_err());

        let action = db.create_collection("Action").unwrap();
        let all = db.list_collections().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "Action");
        assert_eq!(all[1].name, "Sci-Fi");

        // Update collection
        db.update_collection(sci_fi.id, "Science Fiction").unwrap();
        assert!(db.update_collection(action.id, "science fiction").is_err());

        let updated = db.list_collections().unwrap();
        assert_eq!(updated[1].name, "Science Fiction");

        // Delete collection
        db.delete_collection(action.id).unwrap();
        assert_eq!(db.list_collections().unwrap().len(), 1);

        // TMDB API key setting
        db.set_tmdb_api_key("  test-key-123  ").unwrap();
        assert_eq!(db.get_tmdb_api_key().unwrap(), Some("test-key-123".into()));

        // Clearing with whitespace removes the setting
        db.set_tmdb_api_key("   ").unwrap();
        assert_eq!(db.get_tmdb_api_key().unwrap(), None);
    }

    #[test]
    fn predefined_genres_and_languages_crud_works() {
        let db = Database::open_in_memory().unwrap();

        let genres = db.list_genres().unwrap();
        assert_eq!(genres.len(), PREDEFINED_GENRES.len());
        assert!(genres.iter().any(|g| g.name == "Action"));

        let languages = db.list_languages().unwrap();
        assert_eq!(languages.len(), PREDEFINED_LANGUAGES.len());
        assert!(languages.iter().any(|l| l.name == "English"));
        assert!(languages.iter().any(|l| l.name == "Sinhala"));

        // Create, duplicate check, update, delete genre
        let noir = db.create_genre("Film Noir").unwrap();
        assert!(db.create_genre("film noir").is_err());
        db.update_genre(noir.id, "Neo-Noir").unwrap();
        assert!(db.list_genres().unwrap().iter().any(|g| g.name == "Neo-Noir"));
        db.delete_genre(noir.id).unwrap();
        assert!(!db.list_genres().unwrap().iter().any(|g| g.id == noir.id));

        // Create, duplicate check, update, delete language
        let dutch = db.create_language("Dutch").unwrap();
        assert!(db.create_language("dutch").is_err());
        db.update_language(dutch.id, "Flemish").unwrap();
        assert!(
            db.list_languages()
                .unwrap()
                .iter()
                .any(|l| l.name == "Flemish")
        );
        db.delete_language(dutch.id).unwrap();
        assert!(!db.list_languages().unwrap().iter().any(|l| l.id == dutch.id));
    }
}
