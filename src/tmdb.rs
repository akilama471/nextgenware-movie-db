use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::header::{ACCEPT_LANGUAGE, HeaderMap, HeaderValue, USER_AGENT};
use scraper::{Html, Selector};

use crate::db::Database;
use crate::error::AppError;
use crate::scanner::ScanProgress;

/// A movie search result parsed from TMDB search HTML.
#[derive(Debug, Clone)]
pub struct MovieSearchResult {
    pub tmdb_id: Option<i64>,
    pub title: String,
    pub year: Option<i32>,
    pub description: String,
    pub poster_url: Option<String>,
}

/// Builds a blocking HTTP client configured with browser-like headers for TMDB.
pub fn build_tmdb_client() -> Result<Client, AppError> {
    let mut headers = HeaderMap::new();
    headers.insert(
        USER_AGENT,
        HeaderValue::from_static(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        ),
    );
    headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static("en-US,en;q=0.9"));

    Client::builder()
        .default_headers(headers)
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(AppError::from)
}

/// Scrapes `https://www.themoviedb.org/search/movie?query=...` for matching movies.
pub fn scrape_tmdb_search(
    client: &Client,
    query: &str,
) -> Result<Vec<MovieSearchResult>, AppError> {
    let response = client
        .get("https://www.themoviedb.org/search/movie")
        .query(&[("query", query)])
        .send()?
        .error_for_status()?;

    let html = response.text()?;
    parse_tmdb_search_html(&html)
}

/// Parses TMDB search results HTML into structured `MovieSearchResult` items.
pub fn parse_tmdb_search_html(html: &str) -> Result<Vec<MovieSearchResult>, AppError> {
    let document = Html::parse_document(html);

    let card_sel = Selector::parse("div.search_results.movie div.card.v4.tight")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let title_sel = Selector::parse("div.title a.result h2")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let link_sel = Selector::parse("div.title a.result")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let date_sel = Selector::parse("div.title span.release_date")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let overview_sel = Selector::parse("div.overview p")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let poster_sel = Selector::parse("div.poster img.poster")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;

    let mut results = Vec::new();

    for card in document.select(&card_sel) {
        let title = card
            .select(&title_sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string())
            .unwrap_or_default();

        if title.is_empty() {
            continue;
        }

        let tmdb_id = card
            .select(&link_sel)
            .next()
            .and_then(|el| el.value().attr("href"))
            .and_then(|href| {
                href.strip_prefix("/movie/")
                    .and_then(|rest| rest.split(['-', '?', '/']).next())
                    .and_then(|id_str| id_str.parse::<i64>().ok())
            });

        let year = card
            .select(&date_sel)
            .next()
            .map(|el| el.text().collect::<String>())
            .and_then(|date_text| {
                date_text
                    .split_whitespace()
                    .find(|part| part.len() == 4 && part.chars().all(|c| c.is_ascii_digit()))
                    .and_then(|y| y.parse::<i32>().ok())
            });

        let description = card
            .select(&overview_sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string())
            .unwrap_or_default();

        let poster_url = card
            .select(&poster_sel)
            .next()
            .and_then(|el| el.value().attr("src").or_else(|| el.value().attr("data-src")))
            .map(|src| {
                let full_url = if src.starts_with('/') {
                    format!("https://www.themoviedb.org{src}")
                } else {
                    src.to_string()
                };
                full_url.replace("/w94_and_h141_face/", "/w500/")
            });

        results.push(MovieSearchResult {
            tmdb_id,
            title,
            year,
            description,
            poster_url,
        });
    }

    Ok(results)
}

/// Scores TMDB search results and returns the best automatic match if confident.
#[must_use]
pub fn pick_best_match<'a>(
    title: &str,
    year: Option<i32>,
    results: &'a [MovieSearchResult],
) -> Option<&'a MovieSearchResult> {
    let target = normalize_title(title);
    if target.is_empty() || results.is_empty() {
        return None;
    }

    let mut best: Option<(i32, &'a MovieSearchResult)> = None;

    for (idx, item) in results.iter().enumerate() {
        let candidate = normalize_title(&item.title);
        let mut score = 0_i32;

        if candidate == target {
            score += 100;
        } else if candidate.contains(&target) || target.contains(&candidate) {
            score += 45;
        } else {
            continue;
        }

        match (year, item.year) {
            (Some(y1), Some(y2)) if y1 == y2 => score += 80,
            (Some(y1), Some(y2)) if (y1 - y2).abs() == 1 => score += 30,
            (Some(_), Some(_)) => score -= 40,
            _ => {}
        }

        // Slight preference for earlier (more popular) TMDB results on ties.
        score += (10 - i32::try_from(idx).unwrap_or(10)).max(0);

        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, item));
        }
    }

    best.and_then(|(score, item)| if score >= 80 { Some(item) } else { None })
}

/// Downloads and caches a TMDB poster image locally under `posters_dir`.
pub fn download_poster(
    client: &Client,
    poster_url: &str,
    posters_dir: &Path,
    tmdb_id: i64,
) -> Result<Option<PathBuf>, AppError> {
    std::fs::create_dir_all(posters_dir)?;
    let ext = if poster_url.contains(".png") {
        "png"
    } else {
        "jpg"
    };
    let output_path = posters_dir.join(format!("{tmdb_id}.{ext}"));
    if output_path.exists() {
        return Ok(Some(output_path));
    }

    let bytes = client.get(poster_url).send()?.error_for_status()?.bytes()?;
    std::fs::write(&output_path, &bytes)?;
    Ok(Some(output_path))
}

/// Runs a background batch job matching all unmatched movies (`tmdb_id IS NULL`) via TMDB scraping.
pub fn spawn_tmdb_batch_sync(
    db: Arc<Database>,
    posters_dir: PathBuf,
    tx: mpsc::Sender<ScanProgress>,
    repaint_ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        let missing = match db.list_movies_missing_tmdb() {
            Ok(list) => list,
            Err(err) => {
                let _ = tx.send(ScanProgress::Error(err.to_string()));
                repaint_ctx.request_repaint();
                return;
            }
        };

        if missing.is_empty() {
            let _ = tx.send(ScanProgress::TmdbCompleted {
                matched: 0,
                total: 0,
            });
            repaint_ctx.request_repaint();
            return;
        }

        let client = match build_tmdb_client() {
            Ok(c) => c,
            Err(err) => {
                let _ = tx.send(ScanProgress::Error(err.to_string()));
                repaint_ctx.request_repaint();
                return;
            }
        };

        let total = missing.len();
        let mut matched = 0usize;

        for (idx, (movie_id, title, year)) in missing.into_iter().enumerate() {
            if let Ok(results) = scrape_tmdb_search(&client, &title)
                && let Some(best) = pick_best_match(&title, year, &results)
            {
                let cached_poster = match (best.tmdb_id, best.poster_url.as_deref()) {
                    (Some(tid), Some(url)) => {
                        download_poster(&client, url, &posters_dir, tid).ok().flatten()
                    }
                    _ => None,
                };
                if db
                    .update_tmdb_match(
                        movie_id,
                        best.tmdb_id,
                        Some(&best.title),
                        best.year,
                        &best.description,
                        cached_poster.as_deref().and_then(|p| p.to_str()),
                    )
                    .is_ok()
                {
                    matched += 1;
                }
            }

            let done = idx + 1;
            if done.is_multiple_of(3) || done == total {
                let _ = tx.send(ScanProgress::TmdbProgress { synced: done, total });
                repaint_ctx.request_repaint();
            }

            // Polite delay between requests to reduce rate-limiting/bot-block risk.
            if done < total {
                std::thread::sleep(Duration::from_millis(350));
            }
        }

        let _ = tx.send(ScanProgress::TmdbCompleted { matched, total });
        repaint_ctx.request_repaint();
    });
}

/// Runs a background TMDB search for a single query and sends results back to the UI.
pub fn spawn_tmdb_search(
    query: String,
    tx: mpsc::Sender<Result<Vec<MovieSearchResult>, String>>,
    repaint_ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        let res = build_tmdb_client()
            .and_then(|client| scrape_tmdb_search(&client, &query))
            .map_err(|e| e.to_string());
        let _ = tx.send(res);
        repaint_ctx.request_repaint();
    });
}

/// Applies a user-selected TMDB search result (including poster download) in the background.
pub fn spawn_apply_tmdb_match(
    db: Arc<Database>,
    movie_id: i64,
    result: MovieSearchResult,
    posters_dir: PathBuf,
    tx: mpsc::Sender<ScanProgress>,
    repaint_ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        let cached_poster = match (result.tmdb_id, result.poster_url.as_deref()) {
            (Some(tid), Some(url)) => build_tmdb_client()
                .ok()
                .and_then(|client| download_poster(&client, url, &posters_dir, tid).ok())
                .flatten(),
            _ => None,
        };

        match db.update_tmdb_match(
            movie_id,
            result.tmdb_id,
            Some(&result.title),
            result.year,
            &result.description,
            cached_poster.as_deref().and_then(|p| p.to_str()),
        ) {
            Ok(()) => {
                let _ = tx.send(ScanProgress::TmdbCompleted {
                    matched: 1,
                    total: 1,
                });
            }
            Err(err) => {
                let _ = tx.send(ScanProgress::Error(err.to_string()));
            }
        }
        repaint_ctx.request_repaint();
    });
}

fn normalize_title(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_HTML: &str = r#"
    <div class="search_results movie">
      <div class="card v4 tight">
        <div class="poster">
          <a class="result" href="/movie/27205-inception">
            <img class="poster" src="https://image.tmdb.org/t/p/w94_and_h141_face/abc123.jpg" />
          </a>
        </div>
        <div class="details">
          <div class="title">
            <a class="result" href="/movie/27205-inception"><h2>Inception</h2></a>
            <span class="release_date">July 15, 2010</span>
          </div>
          <div class="overview"><p>Cobb, a skilled thief who commits corporate espionage.</p></div>
        </div>
      </div>
      <div class="card v4 tight">
        <div class="poster">
          <a class="result" href="/movie/99999-inception-doc">
            <img class="poster" data-src="/t/p/w94_and_h141_face/doc.jpg" />
          </a>
        </div>
        <div class="details">
          <div class="title">
            <a class="result" href="/movie/99999-inception-doc"><h2>Inception: Making Of</h2></a>
            <span class="release_date">December 1, 2010</span>
          </div>
          <div class="overview"><p>Behind the scenes.</p></div>
        </div>
      </div>
    </div>
    "#;

    #[test]
    fn parses_tmdb_search_html_correctly() {
        let results = parse_tmdb_search_html(SAMPLE_HTML).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].tmdb_id, Some(27205));
        assert_eq!(results[0].title, "Inception");
        assert_eq!(results[0].year, Some(2010));
        assert_eq!(
            results[0].poster_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w500/abc123.jpg")
        );
        assert!(results[0].description.contains("corporate espionage"));

        assert_eq!(results[1].tmdb_id, Some(99999));
        assert_eq!(
            results[1].poster_url.as_deref(),
            Some("https://www.themoviedb.org/t/p/w500/doc.jpg")
        );
    }

    #[test]
    fn picks_exact_title_and_year_match() {
        let results = parse_tmdb_search_html(SAMPLE_HTML).unwrap();
        let best = pick_best_match("Inception", Some(2010), &results).unwrap();
        assert_eq!(best.tmdb_id, Some(27205));
        assert_eq!(best.title, "Inception");
    }

    #[test]
    fn rejects_low_confidence_mismatch() {
        let results = parse_tmdb_search_html(SAMPLE_HTML).unwrap();
        assert!(pick_best_match("The Matrix", Some(1999), &results).is_none());
    }
}
