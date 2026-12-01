// Library status — async-status / data-loading signals for the Self-Hosted
// bootstrap flow.
//
// Lifted out of `library-store.service.ts` (ticket #191, slice 3) so the data
// store only holds library data + adjustment models, while transient
// async-lifecycle banners (loading / error / empty) live
// alongside each other in a single status surface.
//
// Owned signals:
//
//   - backendLoading      (true while listFolders / listAssets is in flight)
//   - backendError        (last backend error message, cleared on success)
//   - backendEmpty        (true when API returned zero folders)
//
// Writers: `LibraryFetch` flips these during `loadFolderTree`,
// `addLibraryFolder`, and `openSelfHostedFolder`.
// Readers: browse-shell banners and the library-state facade.
//
// The `status` computed collapses the three backend* flags into a single
// state token for consumers that just want the banner enum without
// re-deriving the precedence rules.
//
// Pure presentational state — no async work, no dependencies on the store
// or the fetcher. Moving these signals out of `LibraryStore` does NOT
// create a circular dependency: `LibraryFetch` already injects both the
// store and (now) this service.

import { Injectable, signal } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class LibraryStatusService {
  /** True while listFolders / listAssets is in flight (Self-Hosted only). */
  readonly backendLoading = signal<boolean>(false);
  /** Last backend error message, cleared on successful load. */
  readonly backendError = signal<string | null>(null);
  /** True when the API returned zero folders (index not configured yet). */
  readonly backendEmpty = signal<boolean>(false);
}
