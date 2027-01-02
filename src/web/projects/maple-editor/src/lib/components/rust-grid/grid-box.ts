/** Where a grid is in what scrolls it, in CSS pixels. */
export interface GridBox {
  /** From the top and the left of the scrolled page to the grid. */
  readonly top: number;
  readonly left: number;
  /** From the end of the grid to the end of the page. */
  readonly below: number;
  /** What the scroller shows at once. */
  readonly width: number;
  readonly height: number;
}

export function measureGrid(scroller: HTMLElement, grid: HTMLElement): GridBox {
  const [width, height] = [scroller.clientWidth, scroller.clientHeight];
  const page = scroller.firstElementChild;
  if (scroller === grid || !page) return { top: 0, left: 0, below: 0, width, height };
  const [outer, all, own] = [scroller, page, grid].map((element) =>
    element.getBoundingClientRect(),
  );
  return {
    top: own.top - all.top,
    left: own.left - outer.left,
    below: Math.max(0, all.bottom - own.bottom),
    width,
    height,
  };
}
