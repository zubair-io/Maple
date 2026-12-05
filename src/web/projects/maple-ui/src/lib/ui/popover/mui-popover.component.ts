// MuiPopover — the Maple UI design-system Popover primitive
// (unified-component-catalog.md §2.4; molecules L1, W3 lane B). The
// anchored-floating-container primitive every overlay menu (Context/
// Suggestion/Command Menu) composes. The caller wraps both its anchor
// (trigger) element and this component in one box; that box is the anchor.
// Positioning, flipping, portalling and dismissal come from Angular CDK
// overlay: the panel renders in the overlay container (so no `overflow`
// ancestor clips it), prefers `placement`, flips to the opposite side when
// the viewport has no room, and is pushed back inside the window.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  inject,
  input,
  output,
  viewChild,
} from '@angular/core';
import { CdkConnectedOverlay, type ConnectedPosition } from '@angular/cdk/overlay';

export type MuiPopoverPlacement = 'top' | 'bottom' | 'left' | 'right';

const GAP = 4;
const VIEWPORT_MARGIN = 8;

const BASE_CLASSES =
  'mui-popover min-w-max rounded-lg border border-border bg-surface shadow-[0_12px_28px_rgba(0,0,0,0.35)] outline-none';

const BELOW: ConnectedPosition = {
  originX: 'start',
  originY: 'bottom',
  overlayX: 'start',
  overlayY: 'top',
  offsetY: GAP,
};
const ABOVE: ConnectedPosition = {
  originX: 'start',
  originY: 'top',
  overlayX: 'start',
  overlayY: 'bottom',
  offsetY: -GAP,
};
const RIGHT: ConnectedPosition = {
  originX: 'end',
  originY: 'top',
  overlayX: 'start',
  overlayY: 'top',
  offsetX: GAP,
};
const LEFT: ConnectedPosition = {
  originX: 'start',
  originY: 'top',
  overlayX: 'end',
  overlayY: 'top',
  offsetX: -GAP,
};

const POSITIONS: Record<MuiPopoverPlacement, ConnectedPosition[]> = {
  bottom: [BELOW, ABOVE, { ...BELOW, originX: 'end', overlayX: 'end' }],
  top: [ABOVE, BELOW, { ...ABOVE, originX: 'end', overlayX: 'end' }],
  right: [RIGHT, LEFT, BELOW, ABOVE],
  left: [LEFT, RIGHT, BELOW, ABOVE],
};

function nearestBox(host: HTMLElement): HTMLElement {
  const parent = host.parentElement;
  if (!parent) return host;
  return getComputedStyle(parent).display === 'contents' ? nearestBox(parent) : parent;
}

@Component({
  selector: 'mui-popover',
  standalone: true,
  imports: [CdkConnectedOverlay],
  templateUrl: './mui-popover.component.html',
  host: { class: 'contents' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MuiPopoverComponent {
  readonly open = input<boolean>(false);
  readonly placement = input<MuiPopoverPlacement>('bottom');
  /** `presentation` when the content carries its own role (a `menu`), so
   * assistive tech hears one menu rather than a menu inside a dialog. */
  readonly panelRole = input<'dialog' | 'presentation'>('dialog');
  /** Fires on an outside click or Escape — the caller owns `open` state and
   * is expected to flip it false in response. */
  readonly closeRequested = output<void>();
  /** Fires once the open panel has taken focus, for content (a menu) that
   * moves focus on to its own first entry. */
  readonly opened = output<void>();

  readonly panel = viewChild<ElementRef<HTMLElement>>('panel');

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  // The caller's box that holds both the trigger and this popover: the
  // nearest ancestor that draws a box. Wrappers such as mui-context-menu are
  // `display: contents` and measure as an empty rect at the origin. Read
  // again on every open, since the box can change between opens.
  readonly anchor = computed(() => {
    this.open();
    return new ElementRef(nearestBox(this.host.nativeElement));
  });
  readonly positions = computed(() => POSITIONS[this.placement()]);
  readonly panelClasses = computed(() => `${BASE_CLASSES} placement-${this.placement()}`);
  readonly viewportMargin = VIEWPORT_MARGIN;

  private returnFocusTo: HTMLElement | null = null;

  onAttach(): void {
    this.returnFocusTo =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    // The panel's view is created in the same tick as `attach`; wait for it.
    queueMicrotask(() => this.focusInside());
  }

  onDetach(): void {
    const target = this.returnFocusTo;
    this.returnFocusTo = null;
    const focusIsLost = document.activeElement === null || document.activeElement === document.body;
    if (target?.isConnected && focusIsLost) target.focus();
  }

  onOutsideClick(event: MouseEvent): void {
    if (this.anchorContains(event.target)) return;
    this.closeRequested.emit();
  }

  onKeydown(event: KeyboardEvent): void {
    // A nested menu that handled Escape itself (closing one level) marks it
    // handled; only an unhandled Escape dismisses the whole popover.
    if (event.key === 'Escape' && !event.defaultPrevented) {
      event.preventDefault();
      this.closeRequested.emit();
    }
  }

  // Clicks on the trigger are the caller's to handle (it usually toggles
  // `open`); treating them as outside clicks would close and reopen.
  private anchorContains(target: EventTarget | null): boolean {
    const anchor = this.anchor().nativeElement;
    return target instanceof Node && anchor !== this.host.nativeElement && anchor.contains(target);
  }

  private focusInside(): void {
    const panelEl = this.panel()?.nativeElement;
    if (!panelEl) return;
    const entry = panelEl.querySelector<HTMLElement>('[autofocus]') ?? panelEl;
    entry.focus();
    this.opened.emit();
  }
}
