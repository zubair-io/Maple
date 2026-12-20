// image-canvas.zoom-dom.ts — DOM helpers for the canvas gesture controller
// (`image-canvas.zoom-gestures.ts`).

/**
 * `setPointerCapture` THROWS (`NotFoundError`) when the browser no longer
 * considers the pointer active — a real race when the contact lifts before
 * the handler runs (and the norm for synthetic test events). A failed
 * capture must degrade to uncaptured tracking, never kill the gesture.
 */
export function capturePointer(el: HTMLElement, pointerId: number): void {
  try {
    el.setPointerCapture?.(pointerId);
  } catch {
    // Inactive pointer — continue uncaptured.
  }
}

/** The zoom shortcut a keydown asks for; text fields keep their own keys. */
export function zoomShortcut(e: KeyboardEvent): 'fit' | 'actual-size' | null {
  if (!(e.metaKey || e.ctrlKey)) return null;
  const target = e.target as HTMLElement | null;
  if (target && /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName)) return null;
  if (e.key === '0') return 'fit';
  return e.key === '1' ? 'actual-size' : null;
}
