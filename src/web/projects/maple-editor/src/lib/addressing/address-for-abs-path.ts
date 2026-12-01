import type { MapleAddress } from './maple-address';
import type { ApiFolder } from '../workspace/server-library-io';

/**
 * Inverse of `LibraryStore.absPathFor`: the `slug:relPath` address of an
 * absolute on-disk path, resolved through the registered libraries. When
 * roots nest, the longest matching root wins (the same rule the store's
 * legacy `fs:` branch uses). Matches on whole path segments only, so
 * `/photos/library2` is never claimed by the `/photos/library` root. Falls
 * back to the folder id as the slug for pre-slug-era registrations, exactly
 * as `absPathFor` does in the other direction. `null` when no registered
 * library owns the path.
 */
export function addressForAbsPath(
  absPath: string,
  folders: readonly ApiFolder[],
): MapleAddress | null {
  const owner = folders
    .map((f) => ({ folder: f, root: f.path.replace(/\/+$/, '') }))
    .filter(({ root }) => absPath === root || absPath.startsWith(`${root}/`))
    .reduce<{ folder: ApiFolder; root: string } | null>(
      (best, candidate) =>
        best === null || candidate.root.length > best.root.length ? candidate : best,
      null,
    );
  if (owner === null) return null;
  const relPath = absPath === owner.root ? '' : absPath.slice(owner.root.length + 1);
  return { slug: owner.folder.slug ?? owner.folder.id, relPath };
}
