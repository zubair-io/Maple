interface Spot {
  readonly at: number;
  readonly element: HTMLElement;
  readonly x: number;
  readonly y: number;
}

/** Arrow keys go from one tile in `layer` to the next. Returns which piece has
 * the focus now, or -1 when none had it. */
export function moveFocus(layer: HTMLElement, event: KeyboardEvent): number {
  if (!event.key.startsWith('Arrow')) return -1;
  const pieces = [...layer.querySelectorAll<HTMLElement>('.piece')];
  const spots = pieces.flatMap((piece, at): Spot[] => {
    const element = piece.querySelector<HTMLElement>('button, [tabindex="0"]');
    if (!element) return [];
    const box = piece.getBoundingClientRect();
    return [{ at, element, x: box.left + box.width / 2, y: box.top }];
  });
  const current = spots.find(({ element }) => element === document.activeElement);
  if (!current) return -1;
  const next = nextSpot(
    spots.sort((a, b) => a.y - b.y || a.x - b.x),
    current,
    event.key,
  );
  next?.element.focus();
  return (next ?? current).at;
}

function nextSpot(spots: readonly Spot[], from: Spot, key: string): Spot | undefined {
  const at = spots.indexOf(from);
  if (key === 'ArrowLeft') return spots[at - 1];
  if (key === 'ArrowRight') return spots[at + 1];
  const row =
    key === 'ArrowUp'
      ? [...spots].reverse().find((spot) => spot.y < from.y)?.y
      : spots.find((spot) => spot.y > from.y)?.y;
  return spots
    .filter((spot) => spot.y === row)
    .sort((a, b) => Math.abs(a.x - from.x) - Math.abs(b.x - from.x))[0];
}
