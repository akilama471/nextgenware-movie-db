import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { Film, FolderPlus } from "lucide-react";

import { FoldersModal } from "./components/FoldersModal";
import { formatFileSize, MovieCard } from "./components/MovieCard";
import { MovieDetailModal } from "./components/MovieDetailModal";
import { TopActionBar } from "./components/TopActionBar";
import type {
  ExtensionFilter,
  Movie,
  ScanSummary,
  SortDirection,
  SortField,
  WatchedDirectory,
} from "./types";

export function App() {
  const [movies, setMovies] = useState<Movie[]>([]);
  const [directories, setDirectories] = useState<WatchedDirectory[]>([]);
  const [dbPath, setDbPath] = useState<string>("");

  const [search, setSearch] = useState<string>("");
  const [sortBy, setSortBy] = useState<SortField>("name");
  const [sortDir, setSortDir] = useState<SortDirection>("asc");
  const [extensionFilter, setExtensionFilter] = useState<ExtensionFilter>("all");
  const [watchedOnly, setWatchedOnly] = useState<boolean>(false);

  const [isScanning, setIsScanning] = useState<boolean>(false);
  const [statusMessage, setStatusMessage] = useState<string>("Ready");
  const [showFoldersModal, setShowFoldersModal] = useState<boolean>(false);
  const [selectedMovie, setSelectedMovie] = useState<Movie | null>(null);

  const loadMovies = useCallback(async () => {
    const result = await invoke<Movie[]>("get_movies", {
      query: {
        search,
        sortBy,
        sortDir,
        extensionFilter,
        watchedOnly,
      },
    });
    setMovies(result);
  }, [search, sortBy, sortDir, extensionFilter, watchedOnly]);

  const loadDirectories = useCallback(async () => {
    const dirs = await invoke<WatchedDirectory[]>("list_directories");
    setDirectories(dirs);
  }, []);

  useEffect(() => {
    loadMovies().catch((err) => setStatusMessage(`Error loading movies: ${String(err)}`));
  }, [loadMovies]);

  useEffect(() => {
    loadDirectories().catch(() => {});
    invoke<string>("get_app_data_path")
      .then(setDbPath)
      .catch(() => {});

    const unlistenPromise = listen<ScanSummary | null>("library-updated", (event) => {
      loadMovies().catch(() => {});
      loadDirectories().catch(() => {});
      if (event.payload && typeof event.payload === "object") {
        const s = event.payload;
        setStatusMessage(
          `Scanned ${s.scannedDirs} folder(s): ${s.totalFound} file(s) found, ${s.newlyAdded} new`,
        );
      }
    });

    return () => {
      unlistenPromise.then((unlisten) => unlisten());
    };
  }, [loadMovies, loadDirectories]);

  const handleAddFolder = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Select Movie Folder to Watch",
    });
    if (!selected || typeof selected !== "string") return;

    setIsScanning(true);
    setStatusMessage(`Scanning ${selected}...`);
    try {
      const summary = await invoke<ScanSummary>("add_directory", { path: selected });
      await Promise.all([loadDirectories(), loadMovies()]);
      setStatusMessage(
        `Added folder. Found ${summary.totalFound} movie(s) (${summary.newlyAdded} new).`,
      );
    } catch (err) {
      setStatusMessage(`Failed to add folder: ${String(err)}`);
    } finally {
      setIsScanning(false);
    }
  };

  const handleRemoveFolder = async (id: number) => {
    try {
      await invoke("remove_directory", { id });
      await Promise.all([loadDirectories(), loadMovies()]);
      setStatusMessage("Removed watched folder.");
    } catch (err) {
      setStatusMessage(`Failed to remove folder: ${String(err)}`);
    }
  };

  const handleScanLibrary = async () => {
    setIsScanning(true);
    setStatusMessage("Scanning watched folders...");
    try {
      const summary = await invoke<ScanSummary>("scan_library");
      await Promise.all([loadDirectories(), loadMovies()]);
      setStatusMessage(
        `Scan complete: ${summary.totalFound} movie(s), ${summary.newlyAdded} added, ${summary.removedMissing} removed.`,
      );
    } catch (err) {
      setStatusMessage(`Scan failed: ${String(err)}`);
    } finally {
      setIsScanning(false);
    }
  };

  const handleSortClick = (field: SortField) => {
    if (sortBy === field) {
      setSortDir((prev) => (prev === "asc" ? "desc" : "asc"));
    } else {
      setSortBy(field);
      setSortDir(field === "added_date" ? "desc" : "asc");
    }
  };

  const handlePlayMovie = async (movie: Movie) => {
    try {
      await openPath(movie.filePath);
    } catch (err) {
      setStatusMessage(`Could not open file: ${String(err)}`);
    }
  };

  const handleRevealMovie = async (movie: Movie) => {
    try {
      await revealItemInDir(movie.filePath);
    } catch (err) {
      setStatusMessage(`Could not reveal file: ${String(err)}`);
    }
  };

  const handleToggleWatched = async (movie: Movie) => {
    try {
      await invoke("set_movie_watched", {
        movieId: movie.id,
        watched: !movie.watched,
      });
      await loadMovies();
    } catch (err) {
      setStatusMessage(`Failed to update watched status: ${String(err)}`);
    }
  };

  const handleSaveDetails = async (
    movieId: number,
    title: string,
    year: number | null,
    notes: string,
  ) => {
    await invoke("update_movie_details", { movieId, title, year, notes });
    await loadMovies();
  };

  const totalSizeBytes = useMemo(
    () => movies.reduce((acc, m) => acc + m.fileSize, 0),
    [movies],
  );

  return (
    <div className="app-shell">
      <TopActionBar
        sortBy={sortBy}
        sortDir={sortDir}
        extensionFilter={extensionFilter}
        watchedOnly={watchedOnly}
        search={search}
        isScanning={isScanning}
        directoryCount={directories.length}
        onAddFolder={handleAddFolder}
        onOpenFolders={() => setShowFoldersModal(true)}
        onScanLibrary={handleScanLibrary}
        onSortClick={handleSortClick}
        onExtensionFilterChange={setExtensionFilter}
        onToggleWatchedOnly={() => setWatchedOnly((prev) => !prev)}
        onSearchChange={setSearch}
      />

      <main className="main-content">
        {movies.length === 0 ? (
          <div className="empty-state">
            <div className="empty-icon-ring">
              <Film size={34} />
            </div>
            {directories.length === 0 ? (
              <>
                <h2 style={{ margin: 0, color: "var(--text-primary)", fontSize: "20px" }}>
                  Your Movie Library is Empty
                </h2>
                <p style={{ margin: 0, maxWidth: "420px", fontSize: "13.5px", lineHeight: 1.55 }}>
                  Add one or more local folders to automatically scan and index your{" "}
                  <code>.mp4</code>, <code>.avi</code>, and <code>.mkv</code> movies with
                  thumbnail previews.
                </p>
                <button
                  type="button"
                  className="icon-btn primary"
                  style={{ height: "42px", padding: "0 18px", fontSize: "14px" }}
                  onClick={handleAddFolder}
                >
                  <FolderPlus size={18} />
                  <span>Add Movie Folder</span>
                </button>
              </>
            ) : (
              <>
                <h2 style={{ margin: 0, color: "var(--text-primary)", fontSize: "18px" }}>
                  No Matching Movies Found
                </h2>
                <p style={{ margin: 0, fontSize: "13.5px" }}>
                  Try clearing your search query or changing the format/watched filters.
                </p>
              </>
            )}
          </div>
        ) : (
          <div className="movie-grid">
            {movies.map((movie) => (
              <MovieCard
                key={movie.id}
                movie={movie}
                onPlay={handlePlayMovie}
                onReveal={handleRevealMovie}
                onToggleWatched={handleToggleWatched}
                onInspect={setSelectedMovie}
              />
            ))}
          </div>
        )}
      </main>

      <footer className="status-bar">
        <span>{statusMessage}</span>
        <span>
          {movies.length} {movies.length === 1 ? "movie" : "movies"} &bull;{" "}
          {formatFileSize(totalSizeBytes)} &bull; {directories.length} watched{" "}
          {directories.length === 1 ? "folder" : "folders"}
        </span>
      </footer>

      {showFoldersModal && (
        <FoldersModal
          directories={directories}
          dbPath={dbPath}
          onAddFolder={handleAddFolder}
          onRemoveFolder={handleRemoveFolder}
          onClose={() => setShowFoldersModal(false)}
        />
      )}

      {selectedMovie && (
        <MovieDetailModal
          movie={selectedMovie}
          onSave={handleSaveDetails}
          onPlay={handlePlayMovie}
          onReveal={handleRevealMovie}
          onClose={() => setSelectedMovie(null)}
        />
      )}
    </div>
  );
}

export default App;
