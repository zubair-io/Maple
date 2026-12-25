import { signal, type WritableSignal } from '@angular/core';

/** A press that moves less than this is a tap. */
const TAP_PX = 10;

const TYPING = 'input, textarea, select, [contenteditable]';

/** Typing keeps every key; a focused button keeps Space, which presses it. */
function controlOwnsKey({ target, key }: KeyboardEvent): boolean {
  const owner = key === ' ' ? `${TYPING}, button` : TYPING;
  return target instanceof Element && target.closest(owner) !== null;
}

interface ViewerHost {
  readonly infoOpen: WritableSignal<boolean>;
  close(): void;
}

/** What shows over the photo in the Transit 5.4 viewer: the bar and Close,
 * hidden while the photo is quiet, and Info when asked for. */
export class ViewerChrome {
  readonly quiet = signal(false);

  constructor(private readonly host: ViewerHost) {}

  // fallow-ignore-next-line unused-class-member
  release(dx: number, dy: number): void {
    if (Math.hypot(dx, dy) < TAP_PX) this.toggleQuiet();
  }

  /** True when the key was the viewer's own; Tab also moves the focus. */
  // fallow-ignore-next-line unused-class-member
  handleKey(event: KeyboardEvent): boolean {
    if (event.metaKey || event.ctrlKey || event.altKey || controlOwnsKey(event)) return false;
    if (event.key === 'Tab') this.quiet.set(false);
    const action = this.actions[event.key.toLowerCase()];
    if (!action) return false;
    action();
    event.preventDefault();
    return true;
  }

  private readonly actions: Readonly<Record<string, () => void>> = {
    ' ': () => this.toggleQuiet(),
    i: () => this.host.infoOpen.update((open) => !open),
    escape: () => this.dismiss(),
  };

  private toggleQuiet(): void {
    this.quiet.update((quiet) => !quiet);
  }

  private dismiss(): void {
    if (this.quiet()) this.quiet.set(false);
    else if (this.host.infoOpen()) this.host.infoOpen.set(false);
    else this.host.close();
  }
}
