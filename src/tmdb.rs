use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::header::{ACCEPT_LANGUAGE, HeaderMap, HeaderValue, USER_AGENT};
use scraper::{Html, Selector};

use crate::db::Database;
use crate::error::AppError;
use crate::scanner::ScanProgress;

/// A movie search result parsed from TMDB search HTML (`tmdb_id` in `"movie/{number}"` format).
#[derive(Debug, Clone)]
pub struct MovieSearchResult {
    pub tmdb_id: Option<String>,
    pub title: String,
    pub year: Option<i32>,
    pub description: String,
    pub poster_url: Option<String>,
}

/// Detailed movie metadata scraped from `https://www.themoviedb.org/{tmdb_id}`.
#[derive(Debug, Clone)]
pub struct TmdbMovieDetails {
    pub tmdb_id: String,
    pub title: String,
    pub year: Option<i32>,
    pub country: String,
    pub overview: String,
    pub poster_url: Option<String>,
}

/// Normalizes a TMDB movie identifier or URL into `"movie/{number}"` format (e.g. `"movie/1560275"`).
#[must_use]
pub fn normalize_tmdb_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let after_movie = if let Some(idx) = trimmed.find("/movie/") {
        &trimmed[idx + "/movie/".len()..]
    } else if let Some(rest) = trimmed.strip_prefix("movie/") {
        rest
    } else {
        trimmed
    };

    let digits: String = after_movie
        .split(['-', '?', '/', '#'])
        .next()
        .unwrap_or("")
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();

    if digits.is_empty() {
        None
    } else {
        Some(format!("movie/{digits}"))
    }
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

/// Scrapes detailed movie metadata from `https://www.themoviedb.org/{tmdb_id}`.
pub fn scrape_movie_details(
    client: &Client,
    tmdb_id: &str,
) -> Result<TmdbMovieDetails, AppError> {
    let normalized = normalize_tmdb_id(tmdb_id).ok_or_else(|| {
        AppError::InvalidInput(format!(
            "invalid TMDB ID \"{tmdb_id}\" (expected format: movie/{{number}})"
        ))
    })?;

    let url = format!("https://www.themoviedb.org/{normalized}");
    let html = client.get(&url).send()?.error_for_status()?.text()?;
    parse_tmdb_details_html(&html, &normalized)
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
            .and_then(normalize_tmdb_id);

        let year = card
            .select(&date_sel)
            .next()
            .map(|el| el.text().collect::<String>())
            .and_then(|date_text| extract_year(&date_text));

        let description = card
            .select(&overview_sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string())
            .unwrap_or_default();

        let poster_url = card
            .select(&poster_sel)
            .next()
            .and_then(|el| el.value().attr("src").or_else(|| el.value().attr("data-src")))
            .map(normalize_poster_url);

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

/// Parses a TMDB movie detail page (`https://www.themoviedb.org/movie/{id}`) into `TmdbMovieDetails`.
pub fn parse_tmdb_details_html(html: &str, tmdb_id: &str) -> Result<TmdbMovieDetails, AppError> {
    let normalized_id = normalize_tmdb_id(tmdb_id).unwrap_or_else(|| tmdb_id.to_string());
    let document = Html::parse_document(html);

    let title_sel = Selector::parse("section.header div.title h2 a, div.title h2 a")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let og_title_sel = Selector::parse("meta[property='og:title']")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let year_sel = Selector::parse("div.title span.tag.release_date, span.release_date")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let release_sel = Selector::parse("div.facts span.release")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let overview_sel = Selector::parse("div.overview p")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let og_desc_sel = Selector::parse("meta[property='og:description']")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let poster_sel = Selector::parse("div.poster img.poster, div.image_content img")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;
    let og_img_sel = Selector::parse("meta[property='og:image']")
        .map_err(|e| AppError::InvalidInput(format!("selector error: {e}")))?;

    let title = document
        .select(&title_sel)
        .next()
        .map(|el| el.text().collect::<String>().trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            document
                .select(&og_title_sel)
                .next()
                .and_then(|el| el.value().attr("content"))
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_default();

    let year = document
        .select(&year_sel)
        .next()
        .map(|el| el.text().collect::<String>())
        .and_then(|text| extract_year(&text))
        .or_else(|| {
            document
                .select(&release_sel)
                .next()
                .map(|el| el.text().collect::<String>())
                .and_then(|text| extract_year(&text))
        });

    // Release span often looks like "07/16/2010 (US)".
    let country = document
        .select(&release_sel)
        .next()
        .map(|el| el.text().collect::<String>())
        .and_then(|text| {
            let start = text.rfind('(')?;
            let end = text.rfind(')')?;
            if end > start + 1 {
                Some(text[start + 1..end].trim().to_string())
            } else {
                None
            }
        })
        .unwrap_or_default();

    let overview = document
        .select(&overview_sel)
        .next()
        .map(|el| el.text().collect::<String>().trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            document
                .select(&og_desc_sel)
                .next()
                .and_then(|el| el.value().attr("content"))
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_default();

    let poster_url = document
        .select(&poster_sel)
        .next()
        .and_then(|el| el.value().attr("src").or_else(|| el.value().attr("data-src")))
        .map(normalize_poster_url)
        .or_else(|| {
            document
                .select(&og_img_sel)
                .next()
                .and_then(|el| el.value().attr("content"))
                .map(normalize_poster_url)
        });

    Ok(TmdbMovieDetails {
        tmdb_id: normalized_id,
        title,
        year,
        country,
        overview,
        poster_url,
    })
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
    tmdb_id: &str,
) -> Result<Option<PathBuf>, AppError> {
    std::fs::create_dir_all(posters_dir)?;
    let ext = if poster_url.contains(".png") {
        "png"
    } else {
        "jpg"
    };
    let safe_id = tmdb_id.replace('/', "_");
    let output_path = posters_dir.join(format!("{safe_id}.{ext}"));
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
                let details = best
                    .tmdb_id
                    .as_deref()
                    .and_then(|tid| scrape_movie_details(&client, tid).ok());

                let final_title = details
                    .as_ref()
                    .map(|d| d.title.as_str())
                    .filter(|t| !t.is_empty())
                    .unwrap_or(&best.title);
                let final_year = details.as_ref().and_then(|d| d.year).or(best.year);
                let final_country = details.as_ref().map(|d| d.country.as_str());
                let final_overview = details
                    .as_ref()
                    .map(|d| d.overview.as_str())
                    .filter(|o| !o.is_empty())
                    .unwrap_or(&best.description);
                let final_poster_url = details
                    .as_ref()
                    .and_then(|d| d.poster_url.as_deref())
                    .or(best.poster_url.as_deref());

                let cached_poster = match (best.tmdb_id.as_deref(), final_poster_url) {
                    (Some(tid), Some(url)) => {
                        download_poster(&client, url, &posters_dir, tid).ok().flatten()
                    }
                    _ => None,
                };
                if db
                    .update_tmdb_match(
                        movie_id,
                        best.tmdb_id.as_deref(),
                        Some(final_title),
                        final_year,
                        final_country,
                        final_overview,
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

/// Scrapes movie details directly from `https://www.themoviedb.org/{tmdb_id}` and saves them.
pub fn spawn_fetch_by_tmdb_id(
    db: Arc<Database>,
    movie_id: i64,
    tmdb_id: String,
    posters_dir: PathBuf,
    tx: mpsc::Sender<ScanProgress>,
    repaint_ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        let result = (|| -> Result<(), AppError> {
            let client = build_tmdb_client()?;
            let details = scrape_movie_details(&client, &tmdb_id)?;
            let cached_poster = match details.poster_url.as_deref() {
                Some(url) => download_poster(&client, url, &posters_dir, &details.tmdb_id)
                    .ok()
                    .flatten(),
                None => None,
            };
            db.update_tmdb_match(
                movie_id,
                Some(&details.tmdb_id),
                (!details.title.is_empty()).then_some(details.title.as_str()),
                details.year,
                (!details.country.is_empty()).then_some(details.country.as_str()),
                &details.overview,
                cached_poster.as_deref().and_then(|p| p.to_str()),
            )
        })();

        match result {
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

/// Applies a user-selected TMDB search result (fetching details + poster) in the background.
pub fn spawn_apply_tmdb_match(
    db: Arc<Database>,
    movie_id: i64,
    result: MovieSearchResult,
    posters_dir: PathBuf,
    tx: mpsc::Sender<ScanProgress>,
    repaint_ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        let client = build_tmdb_client().ok();
        let details = client
            .as_ref()
            .zip(result.tmdb_id.as_deref())
            .and_then(|(c, tid)| scrape_movie_details(c, tid).ok());

        let final_title = details
            .as_ref()
            .map(|d| d.title.as_str())
            .filter(|t| !t.is_empty())
            .unwrap_or(&result.title);
        let final_year = details.as_ref().and_then(|d| d.year).or(result.year);
        let final_country = details.as_ref().map(|d| d.country.as_str());
        let final_overview = details
            .as_ref()
            .map(|d| d.overview.as_str())
            .filter(|o| !o.is_empty())
            .unwrap_or(&result.description);
        let final_poster_url = details
            .as_ref()
            .and_then(|d| d.poster_url.as_deref())
            .or(result.poster_url.as_deref());

        let cached_poster = match (client.as_ref(), result.tmdb_id.as_deref(), final_poster_url) {
            (Some(c), Some(tid), Some(url)) => {
                download_poster(c, url, &posters_dir, tid).ok().flatten()
            }
            _ => None,
        };

        match db.update_tmdb_match(
            movie_id,
            result.tmdb_id.as_deref(),
            Some(final_title),
            final_year,
            final_country,
            final_overview,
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

fn normalize_poster_url(src: &str) -> String {
    let full_url = if src.starts_with('/') {
        format!("https://www.themoviedb.org{src}")
    } else {
        src.to_string()
    };
    full_url
        .replace("/w94_and_h141_face/", "/w500/")
        .replace("/w300_and_h450_bestv2/", "/w500/")
}

fn extract_year(text: &str) -> Option<i32> {
    text.split(|c: char| !c.is_ascii_digit())
        .find(|part| part.len() == 4)
        .and_then(|y| y.parse::<i32>().ok())
        .filter(|&y| (1888..=2099).contains(&y))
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

    const SAMPLE_SEARCH_HTML: &str = r#"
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

    const SAMPLE_DETAILS_HTML: &str = r#"
    <section class="header">
      <div class="poster">
        <img class="poster" src="https://image.tmdb.org/t/p/w300_and_h450_bestv2/xyz.jpg" />
      </div>
      <div class="title">
        <h2><a href="/movie/1560275">Sample Movie</a> <span class="tag release_date">(2024)</span></h2>
        <div class="facts">
          <span class="release">08/15/2024 (US)</span>
        </div>
      </div>
      <div class="overview">
        <p>A detailed overview scraped from the movie page.</p>
      </div>
    </section>
    "#;

    #[test]
    fn normalizes_tmdb_id_to_movie_prefix() {
        assert_eq!(
            normalize_tmdb_id("1560275").as_deref(),
            Some("movie/1560275")
        );
        assert_eq!(
            normalize_tmdb_id("movie/1560275").as_deref(),
            Some("movie/1560275")
        );
        assert_eq!(
            normalize_tmdb_id("/movie/27205-inception?language=en-US").as_deref(),
            Some("movie/27205")
        );
        assert!(normalize_tmdb_id("invalid").is_none());
    }

    #[test]
    fn parses_tmdb_search_html_correctly() {
        let results = parse_tmdb_search_html(SAMPLE_SEARCH_HTML).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].tmdb_id.as_deref(), Some("movie/27205"));
        assert_eq!(results[0].title, "Inception");
        assert_eq!(results[0].year, Some(2010));
        assert_eq!(
            results[0].poster_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w500/abc123.jpg")
        );
    }

    #[test]
    fn parses_tmdb_details_html_correctly() {
        let details = parse_tmdb_details_html(SAMPLE_DETAILS_HTML, "movie/1560275").unwrap();
        assert_eq!(details.tmdb_id, "movie/1560275");
        assert_eq!(details.title, "Sample Movie");
        assert_eq!(details.year, Some(2024));
        assert_eq!(details.country, "US");
        assert_eq!(
            details.overview,
            "A detailed overview scraped from the movie page."
        );
        assert_eq!(
            details.poster_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w500/xyz.jpg")
        );
    }

    #[test]
    fn picks_exact_title_and_year_match() {
        let results = parse_tmdb_search_html(SAMPLE_SEARCH_HTML).unwrap();
        let best = pick_best_match("Inception", Some(2010), &results).unwrap();
        assert_eq!(best.tmdb_id.as_deref(), Some("movie/27205"));
        assert_eq!(best.title, "Inception");
    }

    #[test]
    fn rejects_low_confidence_mismatch() {
        let results = parse_tmdb_search_html(SAMPLE_SEARCH_HTML).unwrap();
        assert!(pick_best_match("The Matrix", Some(1999), &results).is_none());
    }
}
