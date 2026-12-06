// MuiOverlayShell — Maple UI Templates (unified-component-catalog.md §5).
// Four-region modal layout: Scrim, Header, Body, Footer. The general-purpose
// surface every organism-level modal (Export, Batch Rename, Batch Metadata,
// Move To, …) is built on — §4.4's note "All built on the Overlay Shell
// template" is this component. Regions only — no content of its own.
// `mui-dialog` is a narrower, opinionated specialization of the same idea
// (fixed prompt/confirm copy + actions); this is the general shell for
// everything else.
//
// Dismissal: Escape and a scrim click both emit `dismissed`. The shell
// renders through CDK overlay (scroll blocked, Escape only when topmost)
// with focus trapped in the panel (see ../internal/overlay-focus).
//
// Scroll containment: Header and Footer are flex-shrink-0 chrome; only Body
// scrolls (`overflow: auto`), so long content never pushes the actions off
// screen.

import { ChangeDetectionStrategy, Component, computed, input } from '@angular/core';
import { NgTemplateOutlet } from '@angular/common';
import { CdkTrapFocus } from '@angular/cdk/a11y';
import { OverlayFocusBase } from '../internal/overlay-focus';

export type MuiOverlayShellSize = 'sm' | 'md' | 'lg' | 'full';

// Under 520 px (phone, closed Duo) a dialog docks to the bottom as a sheet.
const SHEET_ON_PHONE =
  'max-[519px]:max-w-full max-[519px]:rounded-b-none max-[519px]:border-x-0 max-[519px]:border-b-0 max-[519px]:pb-[env(safe-area-inset-bottom)]';

const SIZE_CLASSES: Record<MuiOverlayShellSize, string> = {
  sm: `max-w-[360px] ${SHEET_ON_PHONE}`,
  md: `max-w-[560px] ${SHEET_ON_PHONE}`,
  lg: `max-w-[800px] ${SHEET_ON_PHONE}`,
  full: 'max-h-full h-full max-w-full rounded-none',
};

@Component({
  selector: 'mui-overlay-shell',
  standalone: true,
  imports: [NgTemplateOutlet, CdkTrapFocus],
  templateUrl: './mui-overlay-shell.component.html',
  host: { class: 'contents' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MuiOverlayShellComponent extends OverlayFocusBase {
  readonly size = input<MuiOverlayShellSize>('md');

  protected readonly sizeClasses = computed(() => SIZE_CLASSES[this.size()]);
  /** Accessible name for the `role="dialog"` panel — there's no built-in
   * title (that's Header's job), so the caller supplies one directly. */
  readonly ariaLabel = input<string>('Dialog');
  /** Positions the scrim absolutely within the nearest positioned ancestor
   * instead of fixed to the viewport — for demoing/embedding the shell
   * without it hijacking the whole page (mirrors mui-toast-container's
   * `inline` input). */
  readonly contained = input<boolean>(false);

  protected override renderInline(): boolean {
    return this.contained();
  }
}
