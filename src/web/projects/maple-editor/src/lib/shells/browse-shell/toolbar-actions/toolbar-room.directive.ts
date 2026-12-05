import {
  DestroyRef,
  Directive,
  ElementRef,
  afterNextRender,
  effect,
  inject,
  input,
  signal,
  untracked,
} from '@angular/core';

@Directive({
  selector: '[appToolbarRoom]',
  standalone: true,
  exportAs: 'toolbarRoom',
})
export class ToolbarRoomDirective {
  readonly contentKey = input<unknown>(undefined, { alias: 'appToolbarRoom' });
  readonly crowded = signal(false);

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private widthNeeded = 0;

  constructor() {
    if (typeof ResizeObserver === 'undefined') return;
    const measure = (): void => this.measure();
    const resize = new ResizeObserver(measure);
    const mutation = new MutationObserver(measure);
    afterNextRender(() => {
      resize.observe(this.host);
      mutation.observe(this.host, { childList: true, subtree: true, characterData: true });
      measure();
    });
    // The folded row's width can't be measured, so a change in what the row
    // holds unfolds it and lets the next measurement fold it again if needed.
    effect(() => {
      this.contentKey();
      untracked(() => {
        this.widthNeeded = 0;
        this.crowded.set(false);
      });
    });
    inject(DestroyRef).onDestroy(() => {
      resize.disconnect();
      mutation.disconnect();
    });
  }

  // Folded, the bar is narrower than the row it replaced, so it only
  // unfolds once the bar is as wide as the row was when it overflowed.
  private measure(): void {
    if (this.crowded()) {
      if (this.host.clientWidth >= this.widthNeeded) this.crowded.set(false);
      return;
    }
    if (this.host.scrollWidth > this.host.clientWidth) {
      this.widthNeeded = this.host.scrollWidth;
      this.crowded.set(true);
    }
  }
}
