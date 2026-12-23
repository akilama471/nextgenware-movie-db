import { Database, FolderPlus, Trash2, X } from "lucide-react";
import type { WatchedDirectory } from "../types";

interface FoldersModalProps {
  directories: WatchedDirectory[];
  dbPath: string;
  onAddFolder: () => void;
  onRemoveFolder: (id: number) => void;
  onClose: () => void;
}

export function FoldersModal({
  directories,
  dbPath,
  onAddFolder,
  onRemoveFolder,
  onClose,
}: FoldersModalProps) {
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-panel" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>Watched Movie Folders</h2>
          <button type="button" className="icon-btn" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="modal-body">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: "8px",
              padding: "10px 12px",
              borderRadius: "10px",
              background: "rgba(99, 102, 241, 0.09)",
              border: "1px solid rgba(99, 102, 241, 0.22)",
              fontSize: "12px",
              color: "var(--text-secondary)",
            }}
          >
            <Database size={15} style={{ flexShrink: 0, color: "#818cf8" }} />
            <div style={{ overflow: "hidden", textOverflow: "ellipsis" }}>
              <div style={{ fontWeight: 600, color: "var(--text-primary)" }}>
                SQLite Database Location
              </div>
              <div style={{ wordBreak: "break-all", opacity: 0.85 }}>{dbPath}</div>
            </div>
          </div>

          {directories.length === 0 ? (
            <p style={{ margin: 0, color: "var(--text-muted)", fontSize: "13px" }}>
              No folders configured yet. Add a folder to automatically scan for{" "}
              <code>.mp4</code>, <code>.avi</code>, and <code>.mkv</code> files.
            </p>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
              {directories.map((dir) => (
                <div key={dir.id} className="folder-row">
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <div
                      style={{
                        fontSize: "13px",
                        fontWeight: 500,
                        color: "var(--text-primary)",
                        wordBreak: "break-all",
                      }}
                    >
                      {dir.path}
                    </div>
                    <div style={{ fontSize: "11.5px", color: "var(--text-muted)" }}>
                      {dir.movieCount} {dir.movieCount === 1 ? "movie" : "movies"} indexed
                    </div>
                  </div>
                  <button
                    type="button"
                    className="icon-btn"
                    style={{ color: "#f87171" }}
                    onClick={() => onRemoveFolder(dir.id)}
                    title="Remove folder from library"
                  >
                    <Trash2 size={15} />
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="modal-footer">
          <button type="button" className="icon-btn primary" onClick={onAddFolder}>
            <FolderPlus size={15} />
            <span>Add Folder</span>
          </button>
          <button type="button" className="icon-btn" onClick={onClose}>
            <span>Close</span>
          </button>
        </div>
      </div>
    </div>
  );
}
