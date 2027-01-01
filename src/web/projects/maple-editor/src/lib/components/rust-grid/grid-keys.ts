interface Spot {
  readonly element: HTMLElement;
  readonly x: number;
  readonly y: number;
}

/** Arrow keys go from one tile in `layer` to the next. Returns whether the
 * focus moved. */
export function moveFocus(layer: HTMLElement, event: KeyboardEvent): boolean {
  if (!event.key.startsWith('Arrow')) return false;
  const spots = [...layer.querySelectorAll<HTMLElement>('.piece')].flatMap((piece): Spot[] => {
    const element = piece.querySelector<HTMLElement>('button, [tabindex="0"]');
    if (!element) return [];
    const box = piece.getBoundingClientRect();
    return [{ element, x: box.left + box.width / 2, y: box.top }];
  });
  const current = spots.find(({ element }) => element === document.activeElement);
  if (!current) return false;
  const next = nextSpot(
    spots.sort((a, b) => a.y - b.y || a.x - b.x),
    current,
    event.key,
  );
  next?.element.focus();
  return true;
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
