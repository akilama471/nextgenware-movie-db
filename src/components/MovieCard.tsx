import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { CheckCircle2, Eye, Film, FolderOpen, Info, Play } from "lucide-react";
import type { Movie } from "../types";

interface MovieCardProps {
  movie: Movie;
  onPlay: (movie: Movie) => void;
  onReveal: (movie: Movie) => void;
  onToggleWatched: (movie: Movie) => void;
  onInspect: (movie: Movie) => void;
}

export function formatFileSize(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const idx = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const val = bytes / 1024 ** idx;
  return `${val.toFixed(idx >= 2 ? 1 : 0)} ${units[idx]}`;
}

export function formatAddedDate(unixSeconds: number): string {
  if (!unixSeconds) return "";
  return new Date(unixSeconds * 1000).toLocaleDateString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

export function MovieCard({
  movie,
  onPlay,
  onReveal,
  onToggleWatched,
  onInspect,
}: MovieCardProps) {
  const [imgFailed, setImgFailed] = useState(false);
  const thumbSrc =
    movie.thumbnailPath && !imgFailed ? convertFileSrc(movie.thumbnailPath) : null;

  return (
    <article
      className="movie-card"
      onDoubleClick={() => onPlay(movie)}
      title={movie.filePath}
    >
      <div className="thumb-wrapper">
        {thumbSrc ? (
          <img
            src={thumbSrc}
            alt={movie.title}
            className="thumb-img"
            loading="lazy"
            onError={() => setImgFailed(true)}
          />
        ) : (
          <div className="thumb-fallback">
            <Film size={32} opacity={0.6} />
            <span style={{ fontSize: "11.5px", opacity: 0.75, maxWidth: "90%" }}>
              {movie.title}
            </span>
          </div>
        )}

        <span className="thumb-badge-ext">{movie.extension}</span>

        {movie.watched && (
          <span className="thumb-badge-watched">
            <CheckCircle2 size={11} />
            Watched
          </span>
        )}

        <div className="thumb-overlay">
          <button
            type="button"
            className="overlay-btn play-main"
            onClick={() => onPlay(movie)}
            title="Play in default media player"
          >
            <Play size={18} fill="currentColor" />
          </button>
          <button
            type="button"
            className="overlay-btn"
            onClick={() => onToggleWatched(movie)}
            title={movie.watched ? "Mark as unwatched" : "Mark as watched"}
          >
            <Eye size={16} />
          </button>
          <button
            type="button"
            className="overlay-btn"
            onClick={() => onReveal(movie)}
            title="Show in Explorer"
          >
            <FolderOpen size={16} />
          </button>
          <button
            type="button"
            className="overlay-btn"
            onClick={() => onInspect(movie)}
            title="Movie details & edit"
          >
            <Info size={16} />
          </button>
        </div>
      </div>

      <div className="card-body">
        <h3 className="card-title">
          {movie.title}
          {movie.year ? (
            <span style={{ color: "var(--text-muted)", fontWeight: 400 }}>
              {" "}
              ({movie.year})
            </span>
          ) : null}
        </h3>
        <div className="card-meta">
          <span>{formatFileSize(movie.fileSize)}</span>
          <span>{formatAddedDate(movie.addedAt)}</span>
        </div>
      </div>
    </article>
  );
}
