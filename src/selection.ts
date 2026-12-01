export interface FileEntry { path: string; size: number; modified: number }
export interface DuplicateGroup { size: number; hash: string; files: FileEntry[]; reclaimable: number }
export interface ScanResult {
  root: string; files_scanned: number; bytes_scanned: number; errors: number;
  largest: FileEntry[]; duplicates: DuplicateGroup[]; reclaimable: number;
}

/** Paths to delete from a group so only the newest (or oldest) copy is kept. */
export function extrasInGroup(group: DuplicateGroup, keep: "newest" | "oldest"): string[] {
  const sorted = [...group.files].sort((a, b) =>
    keep === "newest" ? b.modified - a.modified : a.modified - b.modified);
  return sorted.slice(1).map((f) => f.path);
}

/** Groups in which every copy is selected, i.e. deleting would lose the data entirely. */
export function fullySelectedGroups(groups: DuplicateGroup[], selected: Set<string>): DuplicateGroup[] {
  return groups.filter((g) => g.files.every((f) => selected.has(f.path)));
}

/** Size of each selected path, counted once even if it appears in several lists. */
export function selectedBytes(result: ScanResult, selected: Set<string>): number {
  const sizes = new Map<string, number>();
  for (const f of result.largest) sizes.set(f.path, f.size);
  for (const g of result.duplicates) for (const f of g.files) sizes.set(f.path, f.size);
  let total = 0;
  for (const p of selected) total += sizes.get(p) ?? 0;
  return total;
}

/** Drop removed paths from a scan result and recompute duplicate savings. */
export function withoutPaths(result: ScanResult, removed: Set<string>): ScanResult {
  const duplicates = result.duplicates
    .map((g) => {
      const files = g.files.filter((f) => !removed.has(f.path));
      return { ...g, files, reclaimable: g.size * Math.max(files.length - 1, 0) };
    })
    .filter((g) => g.files.length > 1);
  return {
    ...result,
    largest: result.largest.filter((f) => !removed.has(f.path)),
    duplicates,
    reclaimable: duplicates.reduce((s, g) => s + g.reclaimable, 0),
  };
}
