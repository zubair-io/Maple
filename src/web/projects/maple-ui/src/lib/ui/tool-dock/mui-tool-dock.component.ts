// MuiToolDock — the Maple UI design-system Tool Dock organism
// (unified-component-catalog.md §4.2, contract tool-dock.md). One scrolling
// rail of round buttons. The host says which items are selected and which
// hold an edit; the dock reports a press and changes nothing itself.
//
// A host restyles the panel, button fill, outline, icon and label through
// the five `--mui-tool-dock-*` colour properties, and lifts the vertical
// dock's 520 px height cap through `--mui-tool-dock-max-height`.

import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  input,
  output,
  untracked,
} from '@angular/core';
import { MuiIconComponent } from '../icon/mui-icon.component';
import type { MapleIconName } from '../icon/mui-icon.component';

export interface MuiToolDockItem {
  readonly id: string;
  readonly label: string;
  readonly icon: MapleIconName;
  readonly selected: boolean;
  readonly modified?: boolean;
  readonly testId: string;
  readonly divider?: false;
}

export interface MuiToolDockDivider {
  readonly divider: true;
}

export type MuiToolDockEntry = MuiToolDockItem | MuiToolDockDivider;
export type MuiToolDockOrientation = 'vertical' | 'horizontal';

const PANEL =
  'mui-tool-dock flex gap-1 rounded-[14px] bg-[var(--mui-tool-dock-panel,var(--color-surface))] [scrollbar-width:none] [&::-webkit-scrollbar]:hidden';
const PANEL_HORIZONTAL = `${PANEL} is-horizontal h-[72px] w-full flex-row items-center overflow-x-auto px-2.5`;
const PANEL_VERTICAL = `${PANEL} max-h-[var(--mui-tool-dock-max-height,520px)] w-16 flex-col items-center overflow-y-auto py-2.5`;

const CIRCLE =
  'circle relative flex h-9 w-9 items-center justify-center rounded-full border-[0.5px]';
const CIRCLE_SELECTED = `${CIRCLE} border-primary bg-[color-mix(in_srgb,var(--color-primary)_16%,transparent)] text-primary`;
const CIRCLE_RESTING = `${CIRCLE} border-[var(--mui-tool-dock-border,var(--color-border))] bg-[var(--mui-tool-dock-button,var(--color-surface-alt))] text-[var(--mui-tool-dock-icon,var(--color-text-main))]`;

const LABEL = 'label max-w-full truncate font-sans text-[9px] leading-none';
const LABEL_SELECTED = `${LABEL} font-semibold text-primary`;
const LABEL_RESTING = `${LABEL} font-normal text-[var(--mui-tool-dock-label,var(--color-text-muted))]`;

function isItem(entry: MuiToolDockEntry): entry is MuiToolDockItem {
  return entry.divider !== true;
}

@Component({
  selector: 'mui-tool-dock',
  standalone: true,
  imports: [MuiIconComponent],
  templateUrl: './mui-tool-dock.component.html',
  host: { class: 'block' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MuiToolDockComponent {
  readonly entries = input.required<readonly MuiToolDockEntry[]>();
  readonly orientation = input<MuiToolDockOrientation>('vertical');
  readonly testId = input<string>('tool-dock');

  readonly toolSelected = output<string>();
  /** An item became a selected one, however that happened. */
  readonly becameSelected = output<string>();

  protected readonly panelClass = computed(() =>
    this.orientation() === 'horizontal' ? PANEL_HORIZONTAL : PANEL_VERTICAL,
  );

  protected readonly dividerClass = computed(() =>
    this.orientation() === 'horizontal'
      ? 'divider m-1 h-10 w-px flex-none bg-[var(--mui-tool-dock-border,var(--color-border))]'
      : 'divider m-1 h-px w-10 flex-none bg-[var(--mui-tool-dock-border,var(--color-border))]',
  );

  private readonly selectedIds = computed(() =>
    this.entries()
      .filter(isItem)
      .filter((item) => item.selected)
      .map((item) => item.id),
  );

  private knownSelectedIds: readonly string[] | null = null;

  constructor() {
    effect(() => {
      const now = this.selectedIds();
      const before = this.knownSelectedIds;
      this.knownSelectedIds = now;
      if (before === null) return;
      const arrived = now.filter((id) => !before.includes(id));
      untracked(() => arrived.forEach((id) => this.becameSelected.emit(id)));
    });
  }

  protected asItem(entry: MuiToolDockEntry): MuiToolDockItem | null {
    return isItem(entry) ? entry : null;
  }

  protected circleClass(item: MuiToolDockItem): string {
    return item.selected ? CIRCLE_SELECTED : CIRCLE_RESTING;
  }

  protected labelClass(item: MuiToolDockItem): string {
    return item.selected ? LABEL_SELECTED : LABEL_RESTING;
  }
}
