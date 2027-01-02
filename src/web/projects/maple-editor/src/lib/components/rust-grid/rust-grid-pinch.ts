import { RustGrid } from './rust-grid-wasm';

/** Trackpads send a pinch as wheel events with no end; this long without one
 * ends it. */
const WHEEL_END_MS = 120;
/** The most one wheel event counts for, so a mouse wheel's notch is one level. */
const WHEEL_LIMIT = 25;

interface Point {
  readonly x: number;
  readonly y: number;
}

/** Safari's own pinch event for trackpads. */
interface GestureEvent extends UIEvent, MouseEvent {
  readonly scale: number;
}

/** Turns two fingers on a screen, a trackpad pinch or Ctrl with the mouse
 * wheel into the grid's zoom (#6876). */
export class RustGridPinch {
  private readonly listening = new AbortController();
  private source: 'touch' | 'wheel' | 'gesture' | null = null;
  private startDistance = 1;
  private wheelScale = 1;
  private wheelTimer?: ReturnType<typeof setTimeout>;

  constructor(
    private readonly scroller: HTMLElement,
    private readonly canvas: HTMLElement,
    private readonly grid: RustGrid,
    private readonly onChange: () => void = () => undefined,
  ) {
    const options = { passive: false, signal: this.listening.signal };
    scroller.addEventListener('touchstart', this.onTouchStart, options);
    scroller.addEventListener('touchmove', this.onTouchMove, options);
    scroller.addEventListener('touchend', this.onTouchEnd, options);
    scroller.addEventListener('touchcancel', this.onTouchEnd, options);
    scroller.addEventListener('wheel', this.onWheel, options);
    scroller.addEventListener('gesturestart', this.onGesture, options);
    scroller.addEventListener('gesturechange', this.onGesture, options);
    scroller.addEventListener('gestureend', this.onGesture, options);
  }

  stop(): void {
    this.listening.abort();
    clearTimeout(this.wheelTimer);
    this.end();
  }

  /** One level larger (-1) or smaller (1). */
  step(by: number): void {
    this.setCalm();
    this.grid.zoomStep(by);
    this.onChange();
  }

  private begin(source: 'touch' | 'wheel' | 'gesture', at: Point): boolean {
    this.setCalm();
    const { x, y } = this.inCanvas(at);
    if (!this.grid.pinchBegin(x, y)) return false;
    this.source = source;
    // Ends a scroll that still has momentum.
    if (source === 'touch') this.scroller.style.overflowY = 'hidden';
    return true;
  }

  private move(at: Point, scale: number): void {
    const { x, y } = this.inCanvas(at);
    this.grid.pinchMove(x, y, scale, performance.now() / 1000);
    this.onChange();
  }

  private end(): void {
    if (!this.source) return;
    this.source = null;
    this.scroller.style.overflowY = '';
    this.grid.pinchEnd(performance.now() / 1000);
    this.onChange();
  }

  private setCalm(): void {
    this.grid.setCalm(matchMedia('(prefers-reduced-motion: reduce)').matches);
  }

  private inCanvas({ x, y }: Point): Point {
    const box = this.canvas.getBoundingClientRect();
    return { x: x - box.left, y: y - box.top };
  }

  private readonly onTouchStart = (event: TouchEvent): void => {
    const fingers = twoFingers(event);
    if (!fingers || this.source) return;
    if (event.cancelable) event.preventDefault();
    if (this.begin('touch', fingers.middle)) this.startDistance = fingers.distance;
  };

  private readonly onTouchMove = (event: TouchEvent): void => {
    if (this.source !== 'touch') return;
    if (event.cancelable) event.preventDefault();
    const fingers = twoFingers(event);
    if (fingers) this.move(fingers.middle, fingers.distance / this.startDistance);
  };

  private readonly onTouchEnd = (event: TouchEvent): void => {
    if (this.source === 'touch' && event.touches.length < 2) this.end();
  };

  private readonly onWheel = (event: WheelEvent): void => {
    if (!event.ctrlKey) return;
    event.preventDefault();
    if (!this.source) {
      if (!this.begin('wheel', event)) return;
      this.wheelScale = 1;
    }
    if (this.source !== 'wheel') return;
    const delta = Math.max(-WHEEL_LIMIT, Math.min(WHEEL_LIMIT, event.deltaY));
    this.wheelScale *= Math.exp(-delta / 100);
    this.move(event, this.wheelScale);
    clearTimeout(this.wheelTimer);
    this.wheelTimer = setTimeout(() => this.end(), WHEEL_END_MS);
  };

  private readonly onGesture = (event: Event): void => {
    event.preventDefault();
    const gesture = event as GestureEvent;
    if (event.type === 'gesturestart' && !this.source) this.begin('gesture', gesture);
    if (this.source !== 'gesture') return;
    if (event.type === 'gestureend') this.end();
    else this.move(gesture, gesture.scale);
  };
}

function twoFingers(event: TouchEvent): { middle: Point; distance: number } | null {
  const [first, second] = [event.touches[0], event.touches[1]];
  if (!first || !second) return null;
  return {
    middle: {
      x: (first.clientX + second.clientX) / 2,
      y: (first.clientY + second.clientY) / 2,
    },
    distance: Math.max(
      1,
      Math.hypot(first.clientX - second.clientX, first.clientY - second.clientY),
    ),
  };
}
