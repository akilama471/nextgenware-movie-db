import {
  ArrowDownAZ,
  ArrowUpZA,
  CalendarArrowDown,
  CalendarArrowUp,
  Eye,
  Film,
  FolderCog,
  FolderPlus,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import type { ExtensionFilter, SortDirection, SortField } from "../types";

interface TopActionBarProps {
  sortBy: SortField;
  sortDir: SortDirection;
  extensionFilter: ExtensionFilter;
  watchedOnly: boolean;
  search: string;
  isScanning: boolean;
  directoryCount: number;
  onAddFolder: () => void;
  onOpenFolders: () => void;
  onScanLibrary: () => void;
  onSortClick: (field: SortField) => void;
  onExtensionFilterChange: (ext: ExtensionFilter) => void;
  onToggleWatchedOnly: () => void;
  onSearchChange: (value: string) => void;
}

const FORMAT_OPTIONS: ExtensionFilter[] = ["all", "mp4", "avi", "mkv"];

export function TopActionBar({
  sortBy,
  sortDir,
  extensionFilter,
  watchedOnly,
  search,
  isScanning,
  directoryCount,
  onAddFolder,
  onOpenFolders,
  onScanLibrary,
  onSortClick,
  onExtensionFilterChange,
  onToggleWatchedOnly,
  onSearchChange,
}: TopActionBarProps) {
  const isNameSort = sortBy === "name";
  const isDateSort = sortBy === "added_date";

  return (
    <header className="top-bar">
      {/* Left 80%: Icon Button Actions bar panel */}
      <div className="top-bar-actions">
        <div className="brand-chip" title="NextGenWare Movie DB">
          <Film size={16} />
          <span>MovieDB</span>
        </div>

        <button
          type="button"
          className="icon-btn primary"
          onClick={onAddFolder}
          title="Add a movie folder to scan automatically"
        >
          <FolderPlus size={16} />
          <span>Add Folder</span>
        </button>

        <button
          type="button"
          className="icon-btn"
          onClick={onOpenFolders}
          title="Manage watched folders & database location"
        >
          <FolderCog size={16} />
          <span>Folders ({directoryCount})</span>
        </button>

        <button
          type="button"
          className="icon-btn"
          onClick={onScanLibrary}
          disabled={isScanning}
          title="Rescan all watched folders for *.mp4, *.avi, *.mkv"
        >
          <RefreshCw size={16} className={isScanning ? "spin" : ""} />
          <span>{isScanning ? "Scanning..." : "Rescan"}</span>
        </button>

        <div className="toolbar-divider" />

        <button
          type="button"
          className={`icon-btn ${isNameSort ? "active" : ""}`}
          onClick={() => onSortClick("name")}
          title={`Sort by Name (${isNameSort && sortDir === "desc" ? "Descending" : "Ascending"})`}
        >
          {isNameSort && sortDir === "desc" ? (
            <ArrowUpZA size={16} />
          ) : (
            <ArrowDownAZ size={16} />
          )}
          <span>Name {isNameSort ? (sortDir === "asc" ? "↑" : "↓") : ""}</span>
        </button>

        <button
          type="button"
          className={`icon-btn ${isDateSort ? "active" : ""}`}
          onClick={() => onSortClick("added_date")}
          title={`Sort by Added Date (${isDateSort && sortDir === "desc" ? "Newest First" : "Oldest First"})`}
        >
          {isDateSort && sortDir === "asc" ? (
            <CalendarArrowUp size={16} />
          ) : (
            <CalendarArrowDown size={16} />
          )}
          <span>Date {isDateSort ? (sortDir === "asc" ? "↑" : "↓") : ""}</span>
        </button>

        <div className="toolbar-divider" />

        <div className="filter-pills" role="group" aria-label="Filter by file format">
          {FORMAT_OPTIONS.map((fmt) => (
            <button
              key={fmt}
              type="button"
              className={`filter-pill ${extensionFilter === fmt ? "active" : ""}`}
              onClick={() => onExtensionFilterChange(fmt)}
            >
              {fmt.toUpperCase()}
            </button>
          ))}
        </div>

        <button
          type="button"
          className={`icon-btn ${watchedOnly ? "active" : ""}`}
          onClick={onToggleWatchedOnly}
          title="Show watched movies only"
        >
          <Eye size={16} />
          <span>Watched</span>
        </button>
      </div>

      {/* Right 20%: Search box */}
      <div className="top-bar-search">
        <div className="search-box">
          <Search size={15} className="search-icon" />
          <input
            type="text"
            className="search-input"
            value={search}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder="Search movies..."
            aria-label="Search movies by name"
          />
          {search && (
            <button
              type="button"
              className="search-clear"
              onClick={() => onSearchChange("")}
              title="Clear search"
            >
              <X size={12} />
            </button>
          )}
        </div>
      </div>
    </header>
  );
}
