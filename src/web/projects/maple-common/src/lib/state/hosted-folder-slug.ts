import type { LibrarySlugRegistry } from '../addressing/library-slug-registry';
import type { MapleFolderHandle } from '../folder-access/folder-access.types';

/** Stable Hosted address namespace for the selected folder. */
export async function hostedFolderSlug(
  slugRegistry: LibrarySlugRegistry,
  folder: MapleFolderHandle,
): Promise<string> {
  if (folder.native) {
    try {
      return await slugRegistry.register(folder.native);
    } catch (err) {
      // Cache addressing must not make a readable folder fail to open when
      // native identity is unavailable. The session registry still keeps
      // this folder distinct from same-named selections.
      console.warn('LibraryFetch: could not persist the Hosted folder slug', err);
    }
  }
  return slugRegistry.registerFallback(folder);
}
