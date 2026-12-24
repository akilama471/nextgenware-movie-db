/// Application error type returned by backend services.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    #[error("image error: {0}")]
    Image(#[from] image::ImageError),

    #[error("watcher error: {0}")]
    Notify(#[from] notify::Error),

    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("{0}")]
    InvalidInput(String),
}
