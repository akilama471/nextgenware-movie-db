import { useState } from "react";
import { FolderOpen, Play, Save, X } from "lucide-react";
import type { Movie } from "../types";
import { formatAddedDate, formatFileSize } from "./MovieCard";

interface MovieDetailModalProps {
  movie: Movie;
  onSave: (movieId: number, title: string, year: number | null, notes: string) => Promise<void>;
  onPlay: (movie: Movie) => void;
  onReveal: (movie: Movie) => void;
  onClose: () => void;
}

export function MovieDetailModal({
  movie,
  onSave,
  onPlay,
  onReveal,
  onClose,
}: MovieDetailModalProps) {
  const [title, setTitle] = useState(movie.title);
  const [yearText, setYearText] = useState(movie.year ? String(movie.year) : "");
  const [notes, setNotes] = useState(movie.notes);
  const [saving, setSaving] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!title.trim()) return;
    setSaving(true);
    try {
      const parsedYear = yearText.trim() ? Number.parseInt(yearText.trim(), 10) : null;
      await onSave(
        movie.id,
        title.trim(),
        Number.isNaN(parsedYear) ? null : parsedYear,
        notes,
      );
      onClose();
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <form
        className="modal-panel"
        onClick={(e) => e.stopPropagation()}
        onSubmit={handleSubmit}
      >
        <div className="modal-header">
          <h2>Movie Details</h2>
          <button type="button" className="icon-btn" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="modal-body">
          <label className="field-label">
            Title
            <input
              type="text"
              className="text-input"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              required
            />
          </label>

          <label className="field-label">
            Release Year
            <input
              type="number"
              min={1888}
              max={2099}
              className="text-input"
              value={yearText}
              onChange={(e) => setYearText(e.target.value)}
              placeholder="e.g. 2010"
            />
          </label>

          <label className="field-label">
            Notes
            <textarea
              rows={3}
              className="text-area"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="Personal notes, genre, rating..."
            />
          </label>

          <div
            style={{
              padding: "10px 12px",
              borderRadius: "10px",
              background: "var(--bg-canvas)",
              border: "1px solid var(--border-subtle)",
              fontSize: "12px",
              color: "var(--text-secondary)",
              display: "flex",
              flexDirection: "column",
              gap: "4px",
            }}
          >
            <div>
              <strong>File:</strong> {movie.fileName}
            </div>
            <div style={{ wordBreak: "break-all" }}>
              <strong>Path:</strong> {movie.filePath}
            </div>
            <div>
              <strong>Size:</strong> {formatFileSize(movie.fileSize)} &bull;{" "}
              <strong>Format:</strong> {movie.extension.toUpperCase()} &bull;{" "}
              <strong>Added:</strong> {formatAddedDate(movie.addedAt)}
            </div>
          </div>
        </div>

        <div className="modal-footer" style={{ justifyContent: "space-between" }}>
          <div style={{ display: "flex", gap: "8px" }}>
            <button
              type="button"
              className="icon-btn"
              onClick={() => onPlay(movie)}
            >
              <Play size={15} />
              <span>Play</span>
            </button>
            <button
              type="button"
              className="icon-btn"
              onClick={() => onReveal(movie)}
            >
              <FolderOpen size={15} />
              <span>Open Folder</span>
            </button>
          </div>

          <div style={{ display: "flex", gap: "8px" }}>
            <button type="button" className="icon-btn" onClick={onClose}>
              <span>Cancel</span>
            </button>
            <button type="submit" className="icon-btn primary" disabled={saving}>
              <Save size={15} />
              <span>{saving ? "Saving..." : "Save"}</span>
            </button>
          </div>
        </div>
      </form>
    </div>
  );
}
