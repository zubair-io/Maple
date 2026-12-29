import { InjectionToken, type Provider } from '@angular/core';

/** True when the app around the editor draws its own way out of it, so the
 * editor leaves out its Back button. Escape goes back either way. */
export const HOST_WAY_BACK = new InjectionToken<boolean>('HOST_WAY_BACK', {
  providedIn: 'root',
  factory: () => false,
});

export function provideHostWayBack(): Provider {
  return { provide: HOST_WAY_BACK, useValue: true };
}
