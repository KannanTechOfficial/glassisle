import type { DuplicateGroup, DuplicateReport, ScanEntry } from '../types/files';

/** One file or folder that was renamed or moved to the Recycle Bin in the app. */
export type FileChange =
  | { kind: 'removed'; path: string; sizeBytes: number }
  | { kind: 'renamed'; path: string; newPath: string; newName: string };

const isIn = (path: string, folder: string) => {
  if (folder.startsWith('/')) return path.startsWith(`${folder.replace(/\/$/, '')}/`);
  // Windows does not tell large letters from small ones.
  return path.toLowerCase().startsWith(`${folder.replace(/\\$/, '')}\\`.toLowerCase());
};

/** A path after the change; null when it is gone. */
export function movedPath(path: string, change: FileChange): string | null {
  const itself = path === change.path;
  if (!itself && !isIn(path, change.path)) return path;
  if (change.kind === 'removed') return null;
  return `${change.newPath}${path.slice(change.path.length)}`;
}

/** A list of files after the change. */
export function applyToFiles<T extends { path: string; name: string }>(files: T[], change: FileChange): T[] {
  return files.flatMap((file) => {
    const path = movedPath(file.path, change);
    if (path === null) return [];
    if (path === file.path) return [file];
    return [{ ...file, path, name: change.kind === 'renamed' && file.path === change.path ? change.newName : file.name }];
  });
}

/** The contents of a folder after the change: folders above a removed item get smaller, too. */
export function applyToEntries(entries: ScanEntry[], change: FileChange): ScanEntry[] {
  const next = applyToFiles(entries, change);
  if (change.kind !== 'removed') return next;
  return next.map((entry) => (entry.isDir && isIn(change.path, entry.path) ? { ...entry, sizeBytes: Math.max(0, entry.sizeBytes - change.sizeBytes) } : entry));
}

/**
 * A quick listing knows no folder sizes; the ones measured before still hold.
 * Largest first, like a full scan.
 */
export function mergeListing(known: ScanEntry[], listed: ScanEntry[]): ScanEntry[] {
  const before = new Map(known.map((entry) => [entry.path, entry]));
  return listed.map((entry) => (entry.isDir ? (before.get(entry.path) ?? entry) : entry)).sort((a, b) => b.sizeBytes - a.sizeBytes);
}

// -- Duplicates ---------------------------------------------------------------

/** Keeps the groups that still have copies, and counts the wasted space again. */
function withGroups(report: DuplicateReport, groups: DuplicateGroup[]): DuplicateReport {
  const left = groups
    .filter((group) => group.files.length > 1)
    .map((group) => ({ ...group, wastedBytes: group.sizeBytes * (group.files.length - 1) }));
  return { ...report, groups: left, wastedBytes: left.reduce((sum, group) => sum + group.wastedBytes, 0) };
}

/** The duplicates without these files. */
export function withoutFiles(report: DuplicateReport, gone: ReadonlySet<string>): DuplicateReport {
  return withGroups(
    report,
    report.groups.map((group) => ({ ...group, files: group.files.filter((file) => !gone.has(file.path)) })),
  );
}

export function applyToDuplicates(report: DuplicateReport, change: FileChange): DuplicateReport {
  return withGroups(
    report,
    report.groups.map((group) => ({
      ...group,
      files: group.files.flatMap((file) => {
        const path = movedPath(file.path, change);
        return path === null ? [] : [{ ...file, path }];
      }),
    })),
  );
}

/** Every copy except the oldest of each group (the likely original). */
export function copiesOf(report: DuplicateReport): Set<string> {
  return new Set(report.groups.flatMap((group) => group.files.slice(1).map((file) => file.path)));
}

/** Only ticks on files that are still listed: nothing the user can't see is ever removed. */
export function listedMarks(report: DuplicateReport, marked: ReadonlySet<string>): Set<string> {
  return new Set(report.groups.flatMap((group) => group.files.map((file) => file.path)).filter((path) => marked.has(path)));
}
