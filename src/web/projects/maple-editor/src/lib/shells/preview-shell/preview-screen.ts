import { InjectionToken, type Provider } from '@angular/core';

/** `dock` is Preview with a header, a side filmstrip and an action dock.
 * `bar` is the Transit 5.4 viewer: the photo has the whole screen, under a
 * round Close and one bar at its foot. It plays no video or motion clips. */
type PreviewScreen = 'dock' | 'bar';

export const PREVIEW_SCREEN = new InjectionToken<PreviewScreen>('PREVIEW_SCREEN', {
  providedIn: 'root',
  factory: () => 'dock',
});

export function provideViewerBar(): Provider {
  return { provide: PREVIEW_SCREEN, useValue: 'bar' };
}
