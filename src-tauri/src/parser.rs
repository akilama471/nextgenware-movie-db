use std::path::Path;

const RELEASE_TAGS: &[&str] = &[
    "2160p", "1080p", "720p", "480p", "4k", "uhd", "hd", "bluray", "blu-ray", "bdrip", "brrip",
    "webrip", "web-dl", "webdl", "hdrip", "dvdrip", "hdtv", "cam", "ts", "x264", "x265", "h264",
    "h265", "hevc", "av1", "xvid", "divx", "aac", "ac3", "dts", "dd5", "remux", "extended",
    "unrated", "directors", "repack", "proper", "yify", "rarbg",
];

/// Parses a clean movie title and optional release year from a media filename.
#[must_use]
pub fn parse_movie_filename(file_name: &str) -> (String, Option<i32>) {
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);

    let normalized = stem.replace(['.', '_'], " ");
    let tokens: Vec<&str> = normalized.split_whitespace().collect();

    let mut title_tokens: Vec<&str> = Vec::with_capacity(tokens.len());
    let mut detected_year: Option<i32> = None;

    for token in tokens {
        let trimmed = token.trim_matches(|c: char| c == '(' || c == ')' || c == '[' || c == ']');
        let lower = trimmed.to_ascii_lowercase();

        if let Ok(year) = trimmed.parse::<i32>()
            && (1900..=2099).contains(&year)
            && !title_tokens.is_empty()
        {
            detected_year = Some(year);
            break;
        }

        if RELEASE_TAGS.contains(&lower.as_str()) && !title_tokens.is_empty() {
            break;
        }

        if token.starts_with('[') && !title_tokens.is_empty() {
            break;
        }

        title_tokens.push(token);
    }

    let title = if title_tokens.is_empty() {
        stem.trim().to_string()
    } else {
        title_tokens.join(" ").trim_end_matches(['-', ' ']).to_string()
    };

    (title, detected_year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dot_separated_movie_with_year_and_tags() {
        let (title, year) = parse_movie_filename("Inception.2010.1080p.BluRay.x264.mkv");
        assert_eq!(title, "Inception");
        assert_eq!(year, Some(2010));
    }

    #[test]
    fn parses_underscore_and_parenthesized_year() {
        let (title, year) = parse_movie_filename("The_Matrix_(1999)_720p.mp4");
        assert_eq!(title, "The Matrix");
        assert_eq!(year, Some(1999));
    }

    #[test]
    fn keeps_year_when_it_is_the_movie_title() {
        let (title, year) = parse_movie_filename("1917.2019.1080p.WEBRip.mp4");
        assert_eq!(title, "1917");
        assert_eq!(year, Some(2019));
    }

    #[test]
    fn handles_plain_title_without_year() {
        let (title, year) = parse_movie_filename("Spirited Away.avi");
        assert_eq!(title, "Spirited Away");
        assert_eq!(year, None);
    }
}
