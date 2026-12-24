use std::collections::{HashMap, HashSet};

use crate::models::Movie;

/// Reason a movie was flagged as a duplicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateReason {
    FilePath,
    TmdbId,
    Title,
}

impl DuplicateReason {
    /// Returns a short human-readable label for the duplicate reason.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FilePath => "Same file path",
            Self::TmdbId => "Same TMDB ID",
            Self::Title => "Same title",
        }
    }
}

/// A potential duplicate found when adding a new movie.
#[derive(Debug, Clone)]
pub struct DuplicateMatch {
    pub movie: Movie,
    pub reason: DuplicateReason,
}

/// A group of two or more duplicate movies in the library.
#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub title: String,
    pub reason_label: String,
    pub movies: Vec<Movie>,
}

/// Normalizes a movie title for duplicate comparison (lowercase, punctuation stripped, spaces collapsed).
#[must_use]
pub fn normalize_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut prev_space = true;

    for ch in title.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }

    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Checks whether a candidate movie being added matches any existing movies in the library.
#[must_use]
pub fn find_potential_duplicates(
    existing: &[Movie],
    file_path: &str,
    title: &str,
    tmdb_id: Option<&str>,
) -> Vec<DuplicateMatch> {
    let norm_title = normalize_title(title);
    let clean_tmdb = tmdb_id.map(str::trim).filter(|s| !s.is_empty());
    let mut matches = Vec::new();

    for movie in existing {
        if paths_match(&movie.file_path, file_path) {
            matches.push(DuplicateMatch {
                movie: movie.clone(),
                reason: DuplicateReason::FilePath,
            });
            continue;
        }

        if let (Some(cand_tid), Some(existing_tid)) = (
            clean_tmdb,
            movie.tmdb_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        ) && cand_tid.eq_ignore_ascii_case(existing_tid)
        {
            matches.push(DuplicateMatch {
                movie: movie.clone(),
                reason: DuplicateReason::TmdbId,
            });
            continue;
        }

        if !norm_title.is_empty() && normalize_title(&movie.title) == norm_title {
            matches.push(DuplicateMatch {
                movie: movie.clone(),
                reason: DuplicateReason::Title,
            });
        }
    }

    matches
}

/// Groups duplicate movies in the library by shared TMDB ID or normalized title.
#[must_use]
pub fn group_library_duplicates(movies: &[Movie]) -> Vec<DuplicateGroup> {
    if movies.len() < 2 {
        return Vec::new();
    }

    let mut parent: Vec<usize> = (0..movies.len()).collect();
    let mut tmdb_first: HashMap<String, usize> = HashMap::new();
    let mut title_first: HashMap<String, usize> = HashMap::new();

    let mut matched_by_tmdb = vec![false; movies.len()];
    let mut matched_by_title = vec![false; movies.len()];

    for (idx, movie) in movies.iter().enumerate() {
        if let Some(tid) = movie.tmdb_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let key = tid.to_ascii_lowercase();
            if let Some(&first_idx) = tmdb_first.get(&key) {
                union(&mut parent, first_idx, idx);
                matched_by_tmdb[first_idx] = true;
                matched_by_tmdb[idx] = true;
            } else {
                tmdb_first.insert(key, idx);
            }
        }

        let norm = normalize_title(&movie.title);
        if !norm.is_empty() {
            if let Some(&first_idx) = title_first.get(&norm) {
                union(&mut parent, first_idx, idx);
                matched_by_title[first_idx] = true;
                matched_by_title[idx] = true;
            } else {
                title_first.insert(norm, idx);
            }
        }
    }

    let mut components: HashMap<usize, Vec<usize>> = HashMap::new();
    for idx in 0..movies.len() {
        let root = find(&mut parent, idx);
        components.entry(root).or_default().push(idx);
    }

    let mut groups = Vec::new();
    for indices in components.into_values() {
        if indices.len() < 2 {
            continue;
        }

        let has_tmdb = indices.iter().any(|&i| matched_by_tmdb[i]);
        let has_title = indices.iter().any(|&i| matched_by_title[i]);
        let reason_label = match (has_tmdb, has_title) {
            (true, true) => "Same title & TMDB ID".to_string(),
            (true, false) => "Same TMDB ID".to_string(),
            (false, true) => "Same title".to_string(),
            (false, false) => "Duplicate".to_string(),
        };

        let mut group_movies: Vec<Movie> = indices.iter().map(|&i| movies[i].clone()).collect();
        group_movies.sort_by(|a, b| {
            a.title
                .to_ascii_lowercase()
                .cmp(&b.title.to_ascii_lowercase())
                .then_with(|| a.file_path.cmp(&b.file_path))
        });

        let title = group_movies[0].title.clone();
        groups.push(DuplicateGroup {
            title,
            reason_label,
            movies: group_movies,
        });
    }

    groups.sort_by(|a, b| {
        a.title
            .to_ascii_lowercase()
            .cmp(&b.title.to_ascii_lowercase())
    });
    groups
}

/// Returns the set of all movie IDs that belong to at least one duplicate group.
#[must_use]
pub fn duplicate_id_set(groups: &[DuplicateGroup]) -> HashSet<i64> {
    groups
        .iter()
        .flat_map(|g| g.movies.iter().map(|m| m.id))
        .collect()
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let ra = find(parent, a);
    let rb = find(parent, b);
    if ra != rb {
        parent[rb] = ra;
    }
}

fn paths_match(a: &str, b: &str) -> bool {
    #[cfg(windows)]
    {
        a.replace('\\', "/").eq_ignore_ascii_case(&b.replace('\\', "/"))
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_movie(id: i64, title: &str, path: &str, tmdb_id: Option<&str>) -> Movie {
        Movie {
            id,
            title: title.to_string(),
            year: Some(2010),
            country: String::new(),
            file_name: format!("{title}.mp4"),
            file_path: path.to_string(),
            directory_path: "C:/Movies".to_string(),
            extension: "mp4".to_string(),
            file_size: 1_000,
            added_at: 100,
            thumbnail_path: None,
            poster_path: None,
            tmdb_id: tmdb_id.map(str::to_string),
            overview: String::new(),
            watched: false,
            notes: String::new(),
            is_missing: false,
        }
    }

    #[test]
    fn normalizes_titles_consistently() {
        assert_eq!(
            normalize_title("The Matrix: Reloaded!"),
            normalize_title("the  matrix - reloaded")
        );
        assert_eq!(normalize_title("  Inception  "), "inception");
    }

    #[test]
    fn detects_pre_add_duplicates_by_path_tmdb_and_title() {
        let existing = vec![
            make_movie(1, "Inception", "C:/Movies/Inception.mp4", Some("movie/27205")),
            make_movie(2, "Interstellar", "C:/Movies/Interstellar.mkv", None),
        ];

        let by_path = find_potential_duplicates(&existing, "c:\\movies\\inception.mp4", "Other", None);
        assert_eq!(by_path.len(), 1);
        assert_eq!(by_path[0].reason, DuplicateReason::FilePath);

        let by_tmdb =
            find_potential_duplicates(&existing, "D:/New/Inc.mkv", "Different Name", Some("movie/27205"));
        assert_eq!(by_tmdb.len(), 1);
        assert_eq!(by_tmdb[0].reason, DuplicateReason::TmdbId);

        let by_title =
            find_potential_duplicates(&existing, "D:/New/Interstellar.mp4", "Interstellar!", None);
        assert_eq!(by_title.len(), 1);
        assert_eq!(by_title[0].reason, DuplicateReason::Title);
    }

    #[test]
    fn groups_duplicates_transitively() {
        let movies = vec![
            make_movie(1, "Inception", "C:/A/Inception.mp4", Some("movie/27205")),
            make_movie(2, "Inception", "C:/B/Inception.mkv", None),
            make_movie(3, "Inception (Director's Cut)", "C:/C/Inc.mp4", Some("movie/27205")),
            make_movie(4, "Unique Movie", "C:/A/Unique.mp4", Some("movie/999")),
        ];

        let groups = group_library_duplicates(&movies);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].movies.len(), 3);
        assert_eq!(groups[0].reason_label, "Same title & TMDB ID");
    }
}
