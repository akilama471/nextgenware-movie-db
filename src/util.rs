use std::process::Command;

/// Formats a byte count into a human-readable string (e.g. `1.4 GB`).
#[must_use]
pub fn format_file_size(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B".to_string();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut idx = 0;
    while value >= 1024.0 && idx < UNITS.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    if idx >= 2 {
        format!("{value:.1} {}", UNITS[idx])
    } else {
        format!("{value:.0} {}", UNITS[idx])
    }
}

/// Formats a Unix timestamp (seconds) into `Mon DD, YYYY` (UTC).
#[must_use]
pub fn format_added_date(unix_seconds: i64) -> String {
    if unix_seconds <= 0 {
        return String::new();
    }
    let days = unix_seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month_name = MONTHS.get(month.saturating_sub(1) as usize).copied().unwrap_or("Jan");
    format!("{month_name} {day}, {year}")
}

/// Howard Hinnant's `civil_from_days` algorithm (days since 1970-01-01).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m as u32, d as u32)
}

/// Converts a filesystem path into a `file://` URI suitable for `egui` image loaders.
#[must_use]
pub fn path_to_file_uri(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    if normalized.starts_with('/') {
        format!("file://{normalized}")
    } else {
        format!("file:///{normalized}")
    }
}

/// Opens a media file in the OS default player.
pub fn open_movie_file(path: &str) -> Result<(), String> {
    open::that(path).map_err(|e| format!("Could not open file: {e}"))
}

/// Reveals a file in the OS file manager (Windows Explorer `/select`, etc.).
pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(format!("/select,{path}"))
            .spawn()
            .map_err(|e| format!("Could not reveal file: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-R", path])
            .spawn()
            .map_err(|e| format!("Could not reveal file: {e}"))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let target = Path::new(path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string());
        open::that(target).map_err(|e| format!("Could not reveal folder: {e}"))
    }
}

/// Loads the embedded application icon for `eframe`.
#[must_use]
pub fn load_app_icon() -> Option<eframe::egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(eframe::egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_file_sizes_accurately() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(-5), "0 B");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(2048), "2 KB");
        assert_eq!(format_file_size(1_572_864), "1.5 MB");
        assert_eq!(format_file_size(2_147_483_648), "2.0 GB");
    }

    #[test]
    fn formats_unix_timestamps() {
        assert_eq!(format_added_date(0), "");
        assert_eq!(format_added_date(1_700_000_000), "Nov 14, 2023");
    }

    #[test]
    fn converts_paths_to_file_uris() {
        assert_eq!(
            path_to_file_uri(r"C:\Users\Test\thumb.png"),
            "file:///C:/Users/Test/thumb.png"
        );
        assert_eq!(
            path_to_file_uri("/home/user/thumb.png"),
            "file:///home/user/thumb.png"
        );
    }
}
