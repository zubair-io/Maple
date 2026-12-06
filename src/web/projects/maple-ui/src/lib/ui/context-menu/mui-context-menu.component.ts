// MuiContextMenu — the Maple UI design-system Context Menu molecule
// (unified-component-catalog.md §2.4; Built from: Popover, Icon, Text,
// Divider). An action list anchored via MuiPopover; the caller supplies the
// trigger element and owns `open` state, same contract as the underlying
// Popover. Behaviour comes from Angular CDK menu: roving focus, arrows,
// Home/End and typeahead, nested submenus, and `cdkTargetMenuAim`, which
// keeps a submenu open while the pointer travels diagonally towards it.

import {
  ChangeDetectionStrategy,
  Component,
  inject,
  input,
  output,
  viewChild,
} from '@angular/core';
import { InputModalityDetector } from '@angular/cdk/a11y';
import type { ConnectedPosition } from '@angular/cdk/overlay';
import { NgTemplateOutlet } from '@angular/common';
import { CdkMenu, CdkMenuItem, CdkMenuTrigger, CdkTargetMenuAim } from '@angular/cdk/menu';
import { MuiPopoverComponent, type MuiPopoverPlacement } from '../popover/mui-popover.component';
import { MuiIconComponent } from '../icon/mui-icon.component';
import type { MapleIconName } from '../icon/mui-icon.component';
import { MuiTextComponent } from '../text/mui-text.component';
import { MuiDividerComponent } from '../divider/mui-divider.component';

export interface MuiContextMenuItem {
  readonly id: string;
  readonly label: string;
  readonly icon?: MapleIconName;
  readonly disabled?: boolean;
  readonly destructive?: boolean;
  readonly divider?: false;
  /** Entries of a submenu that opens beside this row. */
  readonly children?: readonly MuiContextMenuEntry[];
}

export interface MuiContextMenuDivider {
  readonly divider: true;
}

export type MuiContextMenuEntry = MuiContextMenuItem | MuiContextMenuDivider;

// The panel's 4px padding plus its 1px border: a submenu's first row lines
// up with the row that opened it.
const SUBMENU_ROW_ALIGN = -5;
const SUBMENU_POSITIONS: ConnectedPosition[] = [
  {
    originX: 'end',
    originY: 'top',
    overlayX: 'start',
    overlayY: 'top',
    offsetY: SUBMENU_ROW_ALIGN,
  },
  {
    originX: 'start',
    originY: 'top',
    overlayX: 'end',
    overlayY: 'top',
    offsetY: SUBMENU_ROW_ALIGN,
  },
  {
    originX: 'end',
    originY: 'bottom',
    overlayX: 'start',
    overlayY: 'bottom',
    offsetY: -SUBMENU_ROW_ALIGN,
  },
  {
    originX: 'start',
    originY: 'bottom',
    overlayX: 'end',
    overlayY: 'bottom',
    offsetY: -SUBMENU_ROW_ALIGN,
  },
];

@Component({
  selector: 'mui-context-menu',
  standalone: true,
  imports: [
    NgTemplateOutlet,
    CdkMenu,
    CdkMenuItem,
    CdkMenuTrigger,
    CdkTargetMenuAim,
    MuiPopoverComponent,
    MuiIconComponent,
    MuiTextComponent,
    MuiDividerComponent,
  ],
  templateUrl: './mui-context-menu.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: 'contents' },
})
export class MuiContextMenuComponent {
  readonly open = input<boolean>(false);
  readonly placement = input<MuiPopoverPlacement>('bottom');
  readonly entries = input.required<readonly MuiContextMenuEntry[]>();

  readonly select = output<string>();
  readonly closeRequested = output<void>();

  readonly submenuPositions = SUBMENU_POSITIONS;

  private readonly modality = inject(InputModalityDetector);
  private openSubmenus = 0;
  // Every open submenu at any depth, outermost first, with the row that
  // opened it.
  private readonly openRows: { trigger: CdkMenuTrigger; row: HTMLElement }[] = [];
  private readonly rootMenu = viewChild(CdkMenu);

  asItem(entry: MuiContextMenuEntry): MuiContextMenuItem | null {
    return 'divider' in entry && entry.divider ? null : (entry as MuiContextMenuItem);
  }

  hasChildren(item: MuiContextMenuItem): boolean {
    return (item.children?.length ?? 0) > 0;
  }

  selectItem(item: MuiContextMenuItem): void {
    if (item.disabled || this.hasChildren(item)) return;
    this.select.emit(item.id);
  }

  focusFirstRow(): void {
    this.openSubmenus = 0;
    this.rootMenu()?.focusFirstItem('program');
  }

  // CDK opens submenus on hover only while one is already open, and an
  // inline root menu never counts as open. Open the first submenu here;
  // after that CDK and its menu aim handle hovering, so a diagonal move
  // across other rows keeps the open submenu.
  openOnHover(trigger: CdkMenuTrigger, item: MuiContextMenuItem, fromRoot: boolean): void {
    if (!fromRoot || item.disabled || this.openSubmenus > 0) return;
    if (this.modality.mostRecentModality === 'touch') return;
    trigger.open();
  }

  submenuOpened(trigger: CdkMenuTrigger, row: HTMLElement, fromRoot: boolean): void {
    if (fromRoot) this.openSubmenus++;
    this.openRows.push({ trigger, row });
  }

  submenuClosed(trigger: CdkMenuTrigger, fromRoot: boolean): void {
    if (fromRoot) this.openSubmenus = Math.max(0, this.openSubmenus - 1);
    const at = this.openRows.findIndex((open) => open.trigger === trigger);
    if (at >= 0) this.openRows.splice(at, 1);
  }

  // Escape closes the innermost open submenu and puts focus back on its row;
  // with no submenu open it closes the menu. Focus need not be inside the
  // innermost submenu: one opened by hover leaves focus on the row below
  // it, and CDK would then close the menu that has focus along with every
  // submenu above it. Handled on the rows, before CDK's own handler on the
  // menu sees it.
  onRowKeydown(event: KeyboardEvent): void {
    if (event.key !== 'Escape') return;
    const innermost = this.openRows.at(-1);
    if (!innermost) return;
    event.preventDefault();
    event.stopPropagation();
    innermost.trigger.close();
    innermost.row.focus();
  }

  // The root menu is inline, so CDK has nothing to close on Escape there;
  // Escape inside a submenu never reaches this element (its own overlay).
  onMenuKeydown(event: KeyboardEvent, root: boolean): void {
    if (root && event.key === 'Escape') this.closeRequested.emit();
  }
}
