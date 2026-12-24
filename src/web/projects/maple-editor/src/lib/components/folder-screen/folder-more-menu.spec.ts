import { describe, expect, it } from 'vitest';
import type { MuiContextMenuItem } from '@maple-ui';
import { choiceOf, moreEntries, type MoreState } from './folder-more-menu';

const state = (over: Partial<MoreState> = {}): MoreState => ({
  hasFsAccess: true,
  selecting: false,
  selectedCount: 0,
  allSelected: false,
  settings: { copy: false, paste: false, sync: false },
  filter: 'all',
  sort: 'date',
  thumbSize: 140,
  ...over,
});
const items = (over: Partial<MoreState>) =>
  moreEntries(state(over)).filter((entry): entry is MuiContextMenuItem => 'label' in entry);
const labels = (over: Partial<MoreState>) => items(over).map((item) => item.label);
const checked = (over: Partial<MoreState>, menu: string) =>
  items(over)
    .find((item) => item.label === menu)
    ?.children?.flatMap((child) => ('label' in child && child.icon === 'check' ? child.label : []));

describe('More on the folder screen', () => {
  it('offers selection actions only while there is something to select for', () => {
    expect(labels({})).not.toContain('Select all');
    expect(labels({ selecting: true })).toContain('Select all');
    expect(labels({ selecting: true })).not.toContain('Copy settings');
    expect(labels({ selectedCount: 2, allSelected: true })).toEqual(
      expect.arrayContaining(['Deselect all', 'Flag', 'Copy settings', 'Sync settings…']),
    );
  });

  it('says a browser without folder access imports a copy', () => {
    expect(labels({ hasFsAccess: false })).toContain('Import folder (read-only)…');
  });

  it('marks what is showing now, with the nearest size', () => {
    expect(checked({ filter: 'picks' }, 'Show')).toEqual(['Picks']);
    expect(checked({ sort: 'name' }, 'Sort by')).toEqual(['Name']);
    expect(checked({ thumbSize: 60 }, 'Photo size')).toEqual(['Small']);
    expect(checked({ thumbSize: 180 }, 'Photo size')).toEqual(['Large']);
  });

  it('gives each row back as the choice it stands for', () => {
    const picks = items({}).find((item) => item.label === 'Show')?.children?.[1];
    expect(picks && 'id' in picks && choiceOf(picks.id)).toEqual({
      kind: 'filter',
      filter: 'picks',
    });
  });
});
