export type SortField = "name" | "added_date";
export type SortDirection = "asc" | "desc";
export type ExtensionFilter = "all" | "mp4" | "avi" | "mkv";

export interface Movie {
  id: number;
  title: string;
  year: number | null;
  fileName: string;
  filePath: string;
  directoryPath: string;
  extension: string;
  fileSize: number;
  addedAt: number;
  thumbnailPath: string | null;
  watched: boolean;
  notes: string;
}

export interface WatchedDirectory {
  id: number;
  path: string;
  addedAt: number;
  movieCount: number;
}

export interface MovieQuery {
  search?: string;
  sortBy: SortField;
  sortDir: SortDirection;
  extensionFilter?: string;
  watchedOnly?: boolean;
}

export interface ScanSummary {
  scannedDirs: number;
  totalFound: number;
  newlyAdded: number;
  removedMissing: number;
  thumbnailsGenerated: number;
}
