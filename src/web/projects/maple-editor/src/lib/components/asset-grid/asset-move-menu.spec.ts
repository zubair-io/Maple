// asset-move-menu.spec.ts — the right-click menu's "Move to ▸" row: which
// folders it lists, and that it moves the clicked photo or the whole
// selection through the same move capability a drag uses.

import { signal } from '@angular/core';
import { describe, expect, it, vi } from 'vitest';
import type { MuiContextMenuItem } from '@maple-ui';

import { AssetMoveMenu } from './asset-move-menu';
import { AssetTileMenu, type AssetContextMenu } from './asset-context-menu';
import type { Asset, AssetId } from '../../models/asset';
import type { SidebarEntry } from '../../models/folder';
import type { DragMoveCapability } from '../../workspace/capabilities/drag-move-capability';

const folder = (id: string, label: string, children?: SidebarEntry[]): SidebarEntry => ({
  kind: 'folder',
  id,
  label,
  count: null,
  children,
});

const tree: SidebarEntry[] = [
  {
    kind: 'section',
    id: 'libraries',
    label: 'Libraries',
    count: null,
    children: [
      folder('lib:', 'Photos', [folder('lib:2026', '2026'), folder('lib:kyoto', 'Kyoto')]),
    ],
  },
  { kind: 'smart', id: 'smart:recent', label: 'Recent', count: null },
];

function capability(available = true) {
  return {
    available: signal(available),
    dropDisabledReason: (node: SidebarEntry, source: string | null) =>
      node.id === source ? 'Already here' : null,
    beginMove: vi.fn(),
  } as unknown as DragMoveCapability & { beginMove: ReturnType<typeof vi.fn> };
}

const photo = (id: string) => ({ id: id as AssetId, filename: `${id}.jpg` }) as Asset;
const rightClick = () =>
  ({ clientX: 10, clientY: 20, preventDefault: vi.fn() }) as unknown as MouseEvent;

function tileMenu(
  selected: string[],
  dragMove: DragMoveCapability,
  host: AssetContextMenu | null = null,
) {
  const selection = signal(new Set(selected as AssetId[]));
  const state = {
    selectedAssetIds: () => selection(),
    selectAsset: (id: AssetId) => selection.set(new Set([id])),
  };
  const move = new AssetMoveMenu(
    dragMove,
    () => tree,
    () => 'lib:2026',
  );
  return new AssetTileMenu(host, state, move);
}

describe('AssetMoveMenu', () => {
  it('has no row without a move capability (Hosted)', () => {
    expect(
      new AssetMoveMenu(
        capability(false),
        () => tree,
        () => 'lib:2026',
      ).entry(),
    ).toBeNull();
  });

  it('lists every loaded folder with its parents, and disables the one the grid shows', () => {
    const entry = new AssetMoveMenu(
      capability(),
      () => tree,
      () => 'lib:2026',
    ).entry();
    expect(entry?.label).toBe('Move to');
    const rows = (entry?.children ?? []) as MuiContextMenuItem[];
    expect(rows.map((r) => [r.label, r.disabled])).toEqual([
      ['Photos', false],
      ['Photos / 2026', true],
      ['Photos / Kyoto', false],
    ]);
  });

  it('ignores ids that are not its folders', () => {
    const dragMove = capability();
    const move = new AssetMoveMenu(
      dragMove,
      () => tree,
      () => 'lib:2026',
    );
    expect(move.run('open', ['a' as AssetId])).toBe(false);
    expect(dragMove.beginMove).not.toHaveBeenCalled();
  });
});

describe('AssetTileMenu — Move to', () => {
  it('shows Move to even when the host has no menu', () => {
    const menu = tileMenu([], capability());
    const event = rightClick();
    menu.open(photo('lib:2026/a1'), event);
    expect(event.preventDefault).toHaveBeenCalled();
    expect(menu.shown()?.entries.map((e) => ('id' in e ? e.id : 'divider'))).toEqual(['move-to']);
  });

  it('puts Move to after the host rows, set apart by a divider', () => {
    const host: AssetContextMenu = { entries: () => [{ id: 'open', label: 'Open' }], run: vi.fn() };
    const menu = tileMenu([], capability(), host);
    menu.open(photo('lib:2026/a1'), rightClick());
    expect(menu.shown()?.entries.map((e) => ('id' in e ? e.id : 'divider'))).toEqual([
      'open',
      'divider',
      'move-to',
    ]);
  });

  it('moves the whole selection when the clicked photo is part of it', () => {
    const dragMove = capability();
    const menu = tileMenu(['lib:2026/a1', 'lib:2026/a2'], dragMove);
    menu.open(photo('lib:2026/a2'), rightClick());
    menu.run('move-to:lib:kyoto');
    expect(dragMove.beginMove).toHaveBeenCalledWith(
      ['lib:2026/a1', 'lib:2026/a2'],
      'lib:2026',
      expect.objectContaining({ id: 'lib:kyoto' }),
      'move',
    );
  });

  it('moves only the clicked photo when it was not selected', () => {
    const dragMove = capability();
    const menu = tileMenu(['lib:2026/a1', 'lib:2026/a2'], dragMove);
    menu.open(photo('lib:2026/a3'), rightClick());
    menu.run('move-to:lib:kyoto');
    expect(dragMove.beginMove).toHaveBeenCalledWith(
      ['lib:2026/a3'],
      'lib:2026',
      expect.objectContaining({ id: 'lib:kyoto' }),
      'move',
    );
  });

  it('passes the host its own rows', () => {
    const host: AssetContextMenu = { entries: () => [{ id: 'open', label: 'Open' }], run: vi.fn() };
    const dragMove = capability();
    const menu = tileMenu([], dragMove, host);
    menu.open(photo('lib:2026/a1'), rightClick());
    menu.run('open');
    expect(host.run).toHaveBeenCalledWith(expect.objectContaining({ id: 'lib:2026/a1' }), 'open');
    expect(dragMove.beginMove).not.toHaveBeenCalled();
  });
});
