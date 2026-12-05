// Shared open/close wiring behind every full-viewport modal in this library
// (mui-dialog, mui-overlay-shell — unified-component-catalog.md §§3, 5).
// Not part of the public API surface (see ../public-api.ts).
//
// The modal renders through Angular CDK overlay: it is portalled into the
// overlay container (no ancestor's stacking context or `overflow` can trap
// it), page scroll is blocked while it is open, and Escape comes from the
// overlay keyboard dispatcher, which hands each key only to the topmost
// overlay, so Escape in a menu opened from a dialog closes the menu alone.
// Each subclass marks its panel `cdkTrapFocus`, so Tab stays inside.

import {
  DestroyRef,
  Directive,
  ElementRef,
  TemplateRef,
  ViewContainerRef,
  effect,
  inject,
  input,
  output,
  viewChild,
} from '@angular/core';
import { Overlay, type OverlayRef } from '@angular/cdk/overlay';
import { TemplatePortal } from '@angular/cdk/portal';

@Directive()
export abstract class OverlayFocusBase {
  readonly open = input<boolean>(false);

  /** Fires on Escape or a scrim click. */
  readonly dismissed = output<void>();

  readonly panel = viewChild<ElementRef<HTMLElement>>('panel');
  protected readonly modal = viewChild.required<TemplateRef<unknown>>('modal');

  private readonly overlay = inject(Overlay);
  private readonly viewContainer = inject(ViewContainerRef);
  private overlayRef: OverlayRef | null = null;
  private previousFocus: HTMLElement | null = null;

  constructor() {
    effect(() => (this.open() && !this.renderInline() ? this.attach() : this.detach()));
    effect(() => (this.open() ? this.focusOnOpen() : this.restoreFocus()));
    inject(DestroyRef).onDestroy(() => this.detach());
  }

  /** `true` renders the modal in place instead of in the overlay container
   * (mui-overlay-shell's `contained` demo mode). */
  protected renderInline(): boolean {
    return false;
  }

  /** Element to focus once the overlay opens, in place of the panel itself.
   * `undefined` (the default) keeps the panel focus. mui-dialog overrides
   * this to focus Cancel for a `destructive` confirm, so an accidental Enter
   * right after opening can't complete it. */
  protected focusTarget(): { focus(): void } | undefined {
    return undefined;
  }

  /** Emits `dismissed` for Escape and a scrim click alike. mui-dialog
   * overrides this to ignore both while a request is in flight. */
  protected requestDismiss(): void {
    this.dismissed.emit();
  }

  onScrimClick(): void {
    this.requestDismiss();
  }

  onInlineKeydown(event: KeyboardEvent): void {
    if (this.renderInline() && event.key === 'Escape') this.requestDismiss();
  }

  private attach(): void {
    if (this.overlayRef) return;
    const overlayRef = this.overlay.create({
      positionStrategy: this.overlay.position().global(),
      scrollStrategy: this.overlay.scrollStrategies.block(),
      hasBackdrop: false,
    });
    overlayRef.keydownEvents().subscribe((event) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      event.preventDefault();
      this.requestDismiss();
    });
    overlayRef.attach(new TemplatePortal(this.modal(), this.viewContainer));
    this.overlayRef = overlayRef;
  }

  private detach(): void {
    this.overlayRef?.dispose();
    this.overlayRef = null;
  }

  private focusOnOpen(): void {
    if (this.previousFocus === null) {
      const active = document.activeElement;
      this.previousFocus =
        active instanceof HTMLElement && active !== document.body ? active : null;
    }
    queueMicrotask(() => {
      if (!this.open()) return;
      const target = this.focusTarget();
      if (target) target.focus();
      else this.panel()?.nativeElement.focus();
    });
  }

  private restoreFocus(): void {
    const previous = this.previousFocus;
    this.previousFocus = null;
    if (!previous) return;
    queueMicrotask(() => {
      const active = document.activeElement;
      if (previous.isConnected && (active === document.body || !active?.isConnected)) {
        previous.focus();
      }
    });
  }
}
