import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { afterEach, describe, expect, it } from 'vitest';

import { MuiContextMenuComponent, type MuiContextMenuEntry } from './mui-context-menu.component';

const ENTRIES: readonly MuiContextMenuEntry[] = [
  { id: 'rename', label: 'Rename', icon: 'edit' },
  { id: 'duplicate', label: 'Duplicate', icon: 'copy' },
  {
    id: 'move',
    label: 'Move to',
    children: [
      { id: 'move-photos', label: 'Photos' },
      { id: 'move-notes', label: 'Notes' },
    ],
  },
  { divider: true },
  { id: 'delete', label: 'Delete', icon: 'trash', destructive: true },
  { id: 'locked', label: 'Locked', disabled: true },
  {
    id: 'archive',
    label: 'Archive to',
    disabled: true,
    children: [{ id: 'archive-old', label: 'Old' }],
  },
];

@Component({
  standalone: true,
  imports: [MuiContextMenuComponent],
  template: `
    <div style="position: relative">
      <mui-context-menu
        [open]="open()"
        [entries]="entries"
        (select)="onSelect($event)"
        (closeRequested)="closeCount = closeCount + 1"
      />
    </div>
  `,
})
class HostComponent {
  readonly open = signal(false);
  entries: readonly MuiContextMenuEntry[] = ENTRIES;
  closeCount = 0;
  selected: string[] = [];
  onSelect(id: string): void {
    this.selected.push(id);
  }
}

function render(): ComponentFixture<HostComponent> {
  TestBed.configureTestingModule({ imports: [HostComponent] });
  const fixture = TestBed.createComponent(HostComponent);
  document.body.appendChild(fixture.nativeElement);
  fixture.componentInstance.open.set(true);
  fixture.detectChanges();
  return fixture;
}

function rootMenu(): HTMLElement {
  return document.querySelector('.mui-context-menu:not(.mui-context-submenu)') as HTMLElement;
}

function rootItems(): HTMLButtonElement[] {
  return Array.from(rootMenu().querySelectorAll<HTMLButtonElement>(':scope > .item'));
}

function key(target: HTMLElement, name: string, keyCode: number): void {
  target.dispatchEvent(
    new KeyboardEvent('keydown', { key: name, keyCode, bubbles: true, cancelable: true }),
  );
}

afterEach(() => {
  TestBed.resetTestingModule();
  document.querySelectorAll('.cdk-overlay-container').forEach((el) => el.remove());
});

describe('MuiContextMenuComponent', () => {
  it('renders one menuitem per item and a divider for divider entries', () => {
    render();
    const items = rootItems();
    expect(rootMenu().getAttribute('role')).toBe('menu');
    expect(items.length).toBe(6);
    expect(items.every((item) => item.getAttribute('role') === 'menuitem')).toBe(true);
    expect(rootMenu().querySelectorAll('mui-divider').length).toBe(1);
    expect(items[3].className).toContain('destructive');
  });

  it('wraps the menu in a presentation panel rather than a dialog', () => {
    render();
    expect(document.querySelector('.mui-popover')?.getAttribute('role')).toBe('presentation');
  });

  it('emits select with the item id on click, but not for a disabled item', () => {
    const fixture = render();
    rootItems()[0].click();
    expect(fixture.componentInstance.selected).toEqual(['rename']);

    rootItems()[4].click();
    expect(fixture.componentInstance.selected).toEqual(['rename']);
  });

  it('focuses the first row on open and moves focus with the arrow keys', async () => {
    render();
    await Promise.resolve();
    const items = rootItems();
    expect(document.activeElement).toBe(items[0]);

    key(items[0], 'ArrowDown', 40);
    expect(document.activeElement).toBe(items[1]);
    // Disabled rows stay focusable (WAI-ARIA menu pattern) but never select.
    key(items[1], 'End', 35);
    expect(document.activeElement).toBe(items[5]);
    expect(items[5].getAttribute('aria-disabled')).toBe('true');
  });

  it('opens a submenu beside its row and selects from it', () => {
    const fixture = render();
    const move = rootItems()[2];
    expect(move.getAttribute('aria-haspopup')).toBe('menu');

    move.click();
    fixture.detectChanges();
    const submenu = document.querySelector('.mui-context-submenu') as HTMLElement;
    expect(submenu).toBeTruthy();
    expect(submenu.getAttribute('role')).toBe('menu');
    expect(fixture.componentInstance.selected).toEqual([]);

    submenu.querySelector<HTMLButtonElement>('.item')!.click();
    expect(fixture.componentInstance.selected).toEqual(['move-photos']);
  });

  it('closes only the submenu on Escape inside it, and the whole menu on Escape at the root', () => {
    const fixture = render();
    rootItems()[2].click();
    fixture.detectChanges();
    const submenu = document.querySelector('.mui-context-submenu') as HTMLElement;

    key(submenu, 'Escape', 27);
    fixture.detectChanges();
    expect(document.querySelector('.mui-context-submenu')).toBeNull();
    expect(fixture.componentInstance.closeCount).toBe(0);

    key(rootMenu(), 'Escape', 27);
    expect(fixture.componentInstance.closeCount).toBe(1);
  });

  it('closes only a submenu opened by hover on Escape, and keeps focus on its row', () => {
    const fixture = render();
    const move = rootItems()[2];
    move.focus();
    move.dispatchEvent(new MouseEvent('mouseenter'));
    fixture.detectChanges();
    expect(document.querySelector('.mui-context-submenu')).toBeTruthy();

    // Focus stays on the root row while the pointer opens the submenu.
    key(move, 'Escape', 27);
    fixture.detectChanges();
    expect(document.querySelector('.mui-context-submenu')).toBeNull();
    expect(rootMenu()).toBeTruthy();
    expect(document.activeElement).toBe(move);
    expect(fixture.componentInstance.closeCount).toBe(0);

    key(move, 'Escape', 27);
    expect(fixture.componentInstance.closeCount).toBe(1);
  });

  it('returns focus to the row when Escape closes a submenu opened by the keyboard', () => {
    const fixture = render();
    const move = rootItems()[2];
    move.focus();
    key(move, 'ArrowRight', 39);
    fixture.detectChanges();
    const submenu = document.querySelector('.mui-context-submenu') as HTMLElement;
    const first = submenu.querySelector<HTMLButtonElement>('.item')!;
    expect(document.activeElement).toBe(first);

    key(first, 'Escape', 27);
    fixture.detectChanges();
    expect(document.querySelector('.mui-context-submenu')).toBeNull();
    expect(document.activeElement).toBe(move);
    expect(fixture.componentInstance.closeCount).toBe(0);
  });

  it('closes one level per Escape in nested submenus', () => {
    const fixture = render();
    fixture.componentInstance.entries = [
      {
        id: 'move',
        label: 'Move to',
        children: [{ id: 'notes', label: 'Notes', children: [{ id: 'kyoto', label: 'Kyoto' }] }],
      },
    ];
    fixture.componentInstance.open.set(false);
    fixture.detectChanges();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();

    const move = rootItems()[0];
    move.focus();
    move.dispatchEvent(new MouseEvent('mouseenter'));
    fixture.detectChanges();
    const notes = document.querySelector<HTMLButtonElement>('.mui-context-submenu .item')!;
    notes.click();
    fixture.detectChanges();
    expect(document.querySelectorAll('.mui-context-submenu').length).toBe(2);

    key(move, 'Escape', 27);
    fixture.detectChanges();
    expect(document.querySelectorAll('.mui-context-submenu').length).toBe(1);
    expect(document.activeElement).toBe(notes);

    key(notes, 'Escape', 27);
    fixture.detectChanges();
    expect(document.querySelectorAll('.mui-context-submenu').length).toBe(0);
    expect(document.activeElement).toBe(move);
    expect(fixture.componentInstance.closeCount).toBe(0);
  });

  it('leaves keys it does not handle alone inside a submenu', () => {
    const fixture = render();
    rootItems()[2].click();
    fixture.detectChanges();
    const submenu = document.querySelector('.mui-context-submenu') as HTMLElement;
    const event = new KeyboardEvent('keydown', { key: 'Shift', bubbles: true, cancelable: true });
    submenu.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  });

  it('never opens the submenu of a disabled row', () => {
    const fixture = render();
    const archive = rootItems()[5];
    archive.dispatchEvent(new MouseEvent('mouseenter'));
    archive.click();
    key(archive, 'ArrowRight', 39);
    fixture.detectChanges();
    expect(document.querySelector('.mui-context-submenu')).toBeNull();
  });

  it('scrolls a long submenu inside its panel and keyboard focus reaches its last row', () => {
    const fixture = render();
    const folders = Array.from({ length: 40 }, (_, i) => ({ id: `f${i}`, label: `Folder ${i}` }));
    fixture.componentInstance.entries = [{ id: 'move', label: 'Move to', children: folders }];
    fixture.componentInstance.open.set(false);
    fixture.detectChanges();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();

    rootItems()[0].click();
    fixture.detectChanges();
    const submenu = document.querySelector('.mui-context-submenu') as HTMLElement;
    // Capped at half the screen so it fits above or below its row; the rest scrolls.
    expect(submenu.className).toContain('max-h-[calc(50dvh-8px)]');
    expect(submenu.className).toContain('overflow-y-auto');
    expect(rootMenu().className).toContain('overflow-y-auto');

    const rows = Array.from(submenu.querySelectorAll<HTMLButtonElement>('.item'));
    expect(rows.length).toBe(40);
    rows[0].focus();
    key(rows[0], 'End', 35);
    expect(document.activeElement).toBe(rows[39]);
    rows[39].click();
    expect(fixture.componentInstance.selected).toEqual(['f39']);
  });

  it('closes an open submenu when the menu closes', () => {
    const fixture = render();
    rootItems()[2].click();
    fixture.detectChanges();
    expect(document.querySelector('.mui-context-submenu')).toBeTruthy();

    fixture.componentInstance.open.set(false);
    fixture.detectChanges();
    expect(document.querySelector('.mui-context-submenu')).toBeNull();
  });
});
