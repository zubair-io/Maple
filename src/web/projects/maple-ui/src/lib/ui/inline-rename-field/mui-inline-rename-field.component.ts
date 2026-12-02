// MuiInlineRenameField — Maple UI Molecules-L1 (unified-component-catalog.md
// §2.1, contract inline-rename-field.md). The text field a file name turns
// into while it is being renamed in place.
//
// It is the field only: a host shows its own label and mounts this while
// editing. It holds the rename mechanics once — seeding the draft, taking
// focus, deciding what a submit means, warning about a changed extension and
// showing why a rename failed — and renames nothing itself: the host commits
// and cancels through the two outputs.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  afterNextRender,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { MuiTextComponent } from '../text/mui-text.component';

/** What a submit of `draft` over `original` means. */
export type MuiRenameSubmission =
  | { readonly kind: 'ignore' }
  | { readonly kind: 'cancel' }
  | { readonly kind: 'confirmExtensionChange'; readonly name: string }
  | { readonly kind: 'commit'; readonly name: string };

/** The host's test for whether two names differ in extension. */
export type MuiChangesExtension = (original: string, proposed: string) => boolean;

const NEVER_CHANGES_EXTENSION: MuiChangesExtension = () => false;

export function renameSubmission(
  original: string,
  draft: string,
  changesExtension: MuiChangesExtension,
): MuiRenameSubmission {
  const name = draft.trim();
  if (name.length === 0) return { kind: 'ignore' };
  if (name === original) return { kind: 'cancel' };
  return changesExtension(original, name)
    ? { kind: 'confirmExtensionChange', name }
    : { kind: 'commit', name };
}

@Component({
  selector: 'mui-inline-rename-field',
  standalone: true,
  imports: [MuiTextComponent],
  templateUrl: './mui-inline-rename-field.component.html',
  host: { class: 'block max-w-full' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MuiInlineRenameFieldComponent {
  /** The name being edited. */
  readonly filename = input.required<string>();
  /** Names the `data-testid` of each part for this host: `-field`, `-error`,
   * `-extension-warning`, `-extension-cancel` and `-extension-confirm`. */
  readonly idPrefix = input<string>('rename-field');
  /** The host's reason for the last failed commit. */
  readonly errorText = input<string | null>(null);
  readonly autofocus = input<boolean>(true);
  /** Without one, no rename warns. */
  readonly changesExtension = input<MuiChangesExtension>(NEVER_CHANGES_EXTENSION);

  /** The new name. */
  readonly committed = output<string>();
  readonly cancelled = output<void>();

  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>('field');

  protected readonly draft = signal('');
  protected readonly pendingExtensionChange = signal<string | null>(null);

  constructor() {
    afterNextRender(() => {
      const element = this.field().nativeElement;
      this.draft.set(this.filename());
      element.value = this.filename();
      if (!this.autofocus()) return;
      element.focus();
      element.select();
    });
  }

  protected onInput(event: Event): void {
    this.draft.set((event.target as HTMLInputElement).value);
  }

  protected cancel(event: Event): void {
    event.preventDefault();
    this.cancelled.emit();
  }

  protected keepEditing(): void {
    this.pendingExtensionChange.set(null);
    this.field().nativeElement.focus();
  }

  protected renameAnyway(name: string): void {
    this.pendingExtensionChange.set(null);
    this.committed.emit(name);
  }

  protected submit(event: Event): void {
    event.preventDefault();
    const submission = renameSubmission(this.filename(), this.draft(), this.changesExtension());
    if (submission.kind === 'cancel') this.cancelled.emit();
    else if (submission.kind === 'confirmExtensionChange')
      this.pendingExtensionChange.set(submission.name);
    else if (submission.kind === 'commit') this.committed.emit(submission.name);
  }
}
