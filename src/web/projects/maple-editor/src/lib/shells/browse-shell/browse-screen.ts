import { InjectionToken, type Provider } from '@angular/core';

/** `toolbar` is Browse with a toolbar over the photos, which a host fills
 * with its own actions. `folder` is the Transit 5.4 folder screen: the
 * folder's name and its few controls, photos by day, and a path line. */
type BrowseScreen = 'toolbar' | 'folder';

export const BROWSE_SCREEN = new InjectionToken<BrowseScreen>('BROWSE_SCREEN', {
  providedIn: 'root',
  factory: () => 'toolbar',
});

export function provideFolderScreen(): Provider {
  return { provide: BROWSE_SCREEN, useValue: 'folder' };
}
