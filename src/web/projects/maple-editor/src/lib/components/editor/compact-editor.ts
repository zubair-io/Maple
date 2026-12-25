import { DestroyRef, inject, signal, type Signal } from '@angular/core';

const COMPACT = '(max-width: 759px), (max-height: 560px)';

/** True on phones, a closed Duo and phone landscape, where the adjustments
 * are one ruler with a row of names instead of a panel of sliders. */
export function compactEditor(): Signal<boolean> {
  if (typeof matchMedia !== 'function') return signal(false);
  const query = matchMedia(COMPACT);
  const compact = signal(query.matches);
  const update = () => compact.set(query.matches);
  query.addEventListener?.('change', update);
  inject(DestroyRef).onDestroy(() => query.removeEventListener?.('change', update));
  return compact;
}
