// The window's device pixel ratio as a value the zoom host can react to: it
// changes when the window moves to a display of another density or the page
// zoom changes (#5740).

export function readDevicePixelRatio(): number {
  return (typeof window !== 'undefined' && window.devicePixelRatio) || 1;
}

/**
 * Calls `onChange` whenever the device pixel ratio changes. A resolution
 * media query only fires for the one ratio it was made for, so it is re-armed
 * after every change. Returns the stop function.
 */
export function watchDevicePixelRatio(onChange: (ratio: number) => void): () => void {
  if (typeof window === 'undefined' || !window.matchMedia) return () => {};
  let stopped = false;
  let query: MediaQueryList;
  const arm = (): void => {
    query = window.matchMedia(`(resolution: ${readDevicePixelRatio()}dppx)`);
    query.addEventListener('change', onQueryChange, { once: true });
  };
  const onQueryChange = (): void => {
    if (stopped) return;
    onChange(readDevicePixelRatio());
    arm();
  };
  arm();
  return () => {
    stopped = true;
    query.removeEventListener('change', onQueryChange);
  };
}
