// Chromium File System Access API backend.
// All the quirks of FileSystemDirectoryHandle are encapsulated here so the
// unified service never has to touch the native API directly.
//
// TypeScript's built-in lib does not include the full FS Access API (permission
// methods, showDirectoryPicker options) — we use inline ambient interfaces where
// needed to avoid requiring a separate @types package.

import {
  MapleFolderHandle,
  FolderEntry,
  PersistedHandleRecord,
  FileMetadata,
} from './folder-access.types';
import { openDb, reqToPromise, txDone } from '@maple-ui/util';
import { FolderAccessError, folderPermissionError } from './folder-access.error';

// ── Ambient type patches for FS Access API gaps in TS lib ────────────────────

interface FsHandleWithPermission extends FileSystemDirectoryHandle {
  queryPermission(desc: { mode: 'read' | 'readwrite' }): Promise<PermissionState>;
  requestPermission(desc: { mode: 'read' | 'readwrite' }): Promise<PermissionState>;
}

interface FsFileHandleWithWritable extends FileSystemFileHandle {
  createWritable(): Promise<FileSystemWritableFileStream>;
}

interface WindowWithDirectoryPicker extends Window {
  showDirectoryPicker(opts?: {
    mode?: 'read' | 'readwrite';
    id?: string;
    // A well-known directory name, OR an existing handle whose containing
    // directory the picker should open in — used by fsAccessPickContainingFolder
    // to seed the picker at a dropped file's location.
    startIn?: string | FileSystemHandle;
  }): Promise<FileSystemDirectoryHandle>;
}

async function resolveFileHandle(
  folder: MapleFolderHandle,
  path: string,
  create: boolean,
): Promise<FileSystemFileHandle> {
  if (!folder.native) throw new Error('fs-access: no native handle');
  const parts = path.split('/').filter((part) => part.length > 0 && part !== '.');
  let directory = folder.native;
  for (const part of parts.slice(0, -1)) {
    directory = await directory.getDirectoryHandle(part, { create });
  }
  return directory.getFileHandle(parts.at(-1) ?? '', { create });
}

const IDB_DB_NAME = 'maple-fs-handles';
const IDB_STORE = 'handles';
const IDB_VERSION = 1;

// ── IndexedDB helpers ─────────────────────────────────────────────────────────

function openHandleDb(): Promise<IDBDatabase> {
  return openDb(IDB_DB_NAME, IDB_VERSION, (db) => {
    db.createObjectStore(IDB_STORE, { keyPath: 'key' });
  });
}

async function persistHandle(handle: FileSystemDirectoryHandle): Promise<string> {
  const key = crypto.randomUUID();
  const record: PersistedHandleRecord = {
    key,
    name: handle.name,
    handle,
    accessedAt: Date.now(),
  };
  const db = await openHandleDb();
  const tx = db.transaction(IDB_STORE, 'readwrite');
  tx.objectStore(IDB_STORE).put(record);
  await txDone(tx).finally(() => db.close());
  return key;
}

export async function getPersistedHandles(): Promise<PersistedHandleRecord[]> {
  const db = await openHandleDb();
  const tx = db.transaction(IDB_STORE, 'readonly');
  const result = await reqToPromise(tx.objectStore(IDB_STORE).getAll()).finally(() => db.close());
  return result as PersistedHandleRecord[];
}

export async function removePersistedHandle(key: string): Promise<void> {
  const db = await openHandleDb();
  const tx = db.transaction(IDB_STORE, 'readwrite');
  tx.objectStore(IDB_STORE).delete(key);
  await txDone(tx).finally(() => db.close());
}

// ── Permission helpers ────────────────────────────────────────────────────────

async function verifyPermission(
  handle: FileSystemDirectoryHandle,
  mode: 'read' | 'readwrite',
): Promise<boolean> {
  const h = handle as FsHandleWithPermission;
  if (typeof h.queryPermission !== 'function') {
    // Browser doesn't implement permission API — assume granted (no-op).
    return true;
  }
  if ((await h.queryPermission({ mode })) === 'granted') return true;
  return (await h.requestPermission({ mode })) === 'granted';
}

async function folderPermissions(
  nativeHandle: FileSystemDirectoryHandle,
): Promise<{ read: boolean; write: boolean }> {
  try {
    const write = await verifyPermission(nativeHandle, 'readwrite');
    const read = write || (await verifyPermission(nativeHandle, 'read'));
    if (!read) throw folderPermissionError(nativeHandle.name);
    return { read, write };
  } catch (error) {
    if (error instanceof FolderAccessError) throw error;
    throw folderPermissionError(nativeHandle.name, error);
  }
}

// ── Open folder ───────────────────────────────────────────────────────────────

/**
 * Prompt the user to pick a directory via the FS Access API.
 * Returns null if the user cancels. Permission failures are named errors.
 */
export async function fsAccessOpenFolder(): Promise<MapleFolderHandle | null> {
  let nativeHandle: FileSystemDirectoryHandle;
  try {
    nativeHandle = await (window as unknown as WindowWithDirectoryPicker).showDirectoryPicker({
      mode: 'readwrite',
      id: 'maple-folder',
    });
  } catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError') return null;
    throw folderPermissionError('the selected folder', error);
  }

  return fsAccessOpenDroppedFolder(nativeHandle);
}

/**
 * Normalize a directory handle supplied by drag/drop instead of the picker.
 * Chrome exposes the same permission contract for both entry points.
 */
export async function fsAccessOpenDroppedFolder(
  nativeHandle: FileSystemDirectoryHandle,
): Promise<MapleFolderHandle | null> {
  const { read, write } = await folderPermissions(nativeHandle);

  let persistedKey: string | undefined;
  try {
    persistedKey = await persistHandle(nativeHandle);
  } catch {
    // Non-fatal: continue without persistence.
  }

  return { name: nativeHandle.name, read, write, native: nativeHandle, persistedKey };
}

/**
 * Re-open a previously persisted handle.  The browser will re-prompt for
 * permission if the page has been reloaded.
 */
export async function fsAccessReopenHandle(
  record: PersistedHandleRecord,
): Promise<MapleFolderHandle | null> {
  const nativeHandle = record.handle;
  const { read, write } = await folderPermissions(nativeHandle);
  return {
    name: nativeHandle.name,
    read,
    write,
    native: nativeHandle,
    persistedKey: record.key,
  };
}

/** Request write access for an already-open read-only handle. */
export async function fsAccessRequestWrite(folder: MapleFolderHandle): Promise<boolean> {
  if (!folder.native) return false;
  return verifyPermission(folder.native, 'readwrite');
}

// ── Drop resolution (#2650) ─────────────────────────────────────────────────

/** Result of `fsAccessResolveCommonParent`: the directory that directly
 * contains every dropped file, plus each file's bare name within it. */
export interface CommonParentMatch {
  dir: FileSystemDirectoryHandle;
  fileNames: string[];
}

/**
 * Find the directory that directly (immediately) contains every one of
 * `files`, starting the search at `dir` — which may be a distant ancestor,
 * not the immediate parent, when `dir` came from an already-known folder
 * mounted higher up the tree than where the drop landed.
 *
 * `dir.resolve(file)` walks arbitrarily deep, so a naive "is it contained"
 * check would happily match a file several directories below `dir` and
 * hand back a multi-segment relative path — but Maple's folder mount only
 * ever enumerates a directory's *direct* children as assets, so that file
 * would never match anything by identity. Instead: resolve every file,
 * require they all share the same immediate-parent path (i.e. they're
 * siblings — true of any ordinary OS multi-select drag), then descend `dir`
 * to that shared parent via `getDirectoryHandle` so the returned directory
 * is the files' *actual* containing folder and `fileNames` are bare
 * basenames Maple can match against real top-level assets.
 *
 * Returns null when any file isn't under `dir` at all, or when the files
 * don't share a single immediate parent (they aren't siblings).
 */
export async function fsAccessResolveCommonParent(
  dir: FileSystemDirectoryHandle,
  files: FileSystemFileHandle[],
): Promise<CommonParentMatch | null> {
  const resolved: string[][] = [];
  for (const file of files) {
    let segments: string[] | null;
    try {
      segments = await dir.resolve(file);
    } catch {
      segments = null;
    }
    if (!segments || segments.length === 0) return null;
    resolved.push(segments);
  }

  const parentSegments = resolved[0].slice(0, -1);
  const allSameParent = resolved.every(
    (segments) =>
      segments.length === parentSegments.length + 1 &&
      segments.slice(0, -1).every((seg, i) => seg === parentSegments[i]),
  );
  if (!allSameParent) return null;

  let parent = dir;
  for (const segment of parentSegments) {
    try {
      parent = await parent.getDirectoryHandle(segment);
    } catch {
      return null;
    }
  }
  return { dir: parent, fileNames: resolved.map((segments) => segments.at(-1) ?? '') };
}

/**
 * Prompt a directory picker seeded at `startIn`'s containing folder.
 *
 * The FS Access API gives no way to read a dropped file's parent directory
 * directly (a deliberate privacy boundary — see web.dev's File System Access
 * guide), so when a dropped file isn't inside any folder Maple already has a
 * handle for, this is the only mechanism left to reference-mount it: seed the
 * native picker at the file's location via `startIn` and have the user
 * confirm the folder. Returns null if the user cancels.
 *
 * Deliberately uses its OWN picker `id` ('maple-drop-seed'), distinct from
 * "Open folder"'s ('maple-folder'): Chromium remembers the last directory
 * used for a given `id` and prefers that remembered location over `startIn`
 * on every subsequent call. Sharing 'maple-folder' would mean the seeded
 * picker opens wherever the user last used "Open folder" instead of at the
 * dropped file's actual location, for anyone who's used that button before.
 */
export async function fsAccessPickContainingFolder(
  startIn: FileSystemHandle,
): Promise<FileSystemDirectoryHandle | null> {
  try {
    return await (window as unknown as WindowWithDirectoryPicker).showDirectoryPicker({
      mode: 'readwrite',
      id: 'maple-drop-seed',
      startIn,
    });
  } catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError') return null;
    throw folderPermissionError('the selected folder', error);
  }
}

// ── List entries ──────────────────────────────────────────────────────────────

export async function fsAccessListEntries(folder: MapleFolderHandle): Promise<FolderEntry[]> {
  if (!folder.native) return [];
  const entries: FolderEntry[] = [];
  for await (const [name, handle] of folder.native.entries()) {
    if (handle.kind === 'file') {
      const fileHandle = handle as FileSystemFileHandle;
      entries.push({
        name,
        kind: 'file',
        getFile: () => fileHandle.getFile(),
        getSubFolder: () => Promise.reject(new Error('Not a directory')),
      });
    } else {
      const dirHandle = handle as FileSystemDirectoryHandle;
      entries.push({
        name,
        kind: 'directory',
        getFile: () => Promise.reject(new Error('Not a file')),
        getSubFolder: async (): Promise<MapleFolderHandle> => ({
          name,
          read: folder.read,
          write: folder.write,
          native: dirHandle,
        }),
      });
    }
  }
  return entries;
}

// ── Read file ─────────────────────────────────────────────────────────────────

/**
 * Read a path like '.maple/index.json' relative to the folder.
 * Throws if not found or access denied.
 */
export async function fsAccessReadFile(
  folder: MapleFolderHandle,
  path: string,
): Promise<Uint8Array> {
  const fileHandle = await resolveFileHandle(folder, path, false);
  const file = await fileHandle.getFile();
  return new Uint8Array(await file.arrayBuffer());
}

export async function fsAccessFileMetadata(
  folder: MapleFolderHandle,
  path: string,
): Promise<FileMetadata> {
  const handle = await resolveFileHandle(folder, path, false);
  const file = await handle.getFile();
  return { size: file.size, lastModified: file.lastModified };
}

// ── Write file ────────────────────────────────────────────────────────────────

const activeWrites = new WeakMap<FileSystemDirectoryHandle, Set<Promise<void>>>();

/**
 * Await all in-flight file writes against `folder`'s directory handle to settle.
 */
export async function fsAccessSettleWrites(folder: MapleFolderHandle): Promise<void> {
  if (!folder.native) return;
  const writes = activeWrites.get(folder.native);
  if (!writes) return;
  while (writes.size > 0) {
    await Promise.allSettled(Array.from(writes));
  }
}

/**
 * Write `data` to `path` relative to the folder. Creates intermediate
 * directories as needed. Uses a FileSystemWritableFileStream.
 */
export async function fsAccessWriteFile(
  folder: MapleFolderHandle,
  path: string,
  data: Uint8Array,
): Promise<void> {
  if (!folder.native) throw new Error('fs-access: no native handle');
  if (!folder.write) throw new Error('fs-access: no write permission');
  const dir = folder.native;
  let writes = activeWrites.get(dir);
  if (!writes) {
    writes = new Set();
    activeWrites.set(dir, writes);
  }

  const writePromise = (async () => {
    const fileHandle = await resolveFileHandle(folder, path, true);
    const writable = await (fileHandle as FsFileHandleWithWritable).createWritable();
    try {
      // Copy into a plain ArrayBuffer so the writable stream gets the correct type.
      const ab = new ArrayBuffer(data.byteLength);
      new Uint8Array(ab).set(data);
      await writable.write(ab);
      await writable.close();
    } catch (error) {
      try {
        await writable.abort();
      } catch (cleanupError) {
        throw new AggregateError([error, cleanupError], 'File write and stream cleanup failed');
      }
      throw error;
    }
  })();

  writes.add(writePromise);
  try {
    await writePromise;
  } finally {
    writes.delete(writePromise);
  }
}

// ── Remove file ───────────────────────────────────────────────────────────────

export async function fsAccessRemoveFile(folder: MapleFolderHandle, path: string): Promise<void> {
  if (!folder.native) throw new Error('fs-access: no native handle');
  if (!folder.write) throw new Error('fs-access: no write permission');
  const parts = path.split('/').filter((part) => part.length > 0 && part !== '.');
  let directory = folder.native;
  for (const part of parts.slice(0, -1)) {
    directory = await directory.getDirectoryHandle(part);
  }
  await directory.removeEntry(parts.at(-1) ?? '');
}

// ── Ensure subdirectory ───────────────────────────────────────────────────────

export async function fsAccessEnsureSubdirectory(
  folder: MapleFolderHandle,
  name: string,
): Promise<MapleFolderHandle> {
  if (!folder.native) throw new Error('fs-access: no native handle');
  const parts = name.split('/').filter((p) => p.length > 0 && p !== '.');
  let dir: FileSystemDirectoryHandle = folder.native;
  for (const part of parts) {
    dir = await dir.getDirectoryHandle(part, { create: folder.write });
  }
  return { name, read: folder.read, write: folder.write, native: dir };
}
