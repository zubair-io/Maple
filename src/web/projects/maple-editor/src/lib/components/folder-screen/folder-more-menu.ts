import type { MuiContextMenuEntry, MuiContextMenuItem } from '@maple-ui';
import type { Flag } from '../../models/asset';
import type { CullFilter, SortKey } from '../../state/browse-preferences.service';

/** What the folder screen asks of the shell around it. */
export type FolderAction =
  | 'open-folder'
  | 'import-files'
  | 'export-recipes'
  | 'copy-settings'
  | 'paste-settings'
  | 'sync-settings';

/** A row of More. A row that picks a value carries it. */
export type MoreChoice =
  | { kind: 'action'; action: FolderAction }
  | { kind: 'select-all' }
  | { kind: 'select-none' }
  | { kind: 'flag'; flag: Flag }
  | { kind: 'filter'; filter: CullFilter }
  | { kind: 'sort'; sort: SortKey }
  | { kind: 'size'; size: number };

export interface MoreState {
  hasFsAccess: boolean;
  selecting: boolean;
  selectedCount: number;
  allSelected: boolean;
  settings: { copy: boolean; paste: boolean; sync: boolean };
  filter: CullFilter;
  sort: SortKey;
  thumbSize: number;
}

const FILTERS: readonly [CullFilter, string][] = [
  ['all', 'All photos'],
  ['picks', 'Picks'],
  ['rejected', 'Rejected'],
  ['4stars', '4+ stars'],
  ['edited', 'Edited'],
];
const SORTS: readonly [SortKey, string][] = [
  ['date', 'Date'],
  ['name', 'Name'],
];
const SIZES: readonly [number, string][] = [
  [100, 'Small'],
  [140, 'Medium'],
  [200, 'Large'],
];
const FLAGS: readonly [Flag, string][] = [
  ['pick', 'Pick'],
  ['reject', 'Reject'],
  ['unflagged', 'Remove flag'],
];

const nearestSize = (thumbSize: number): number =>
  SIZES.reduce((best, [size]) =>
    Math.abs(size - thumbSize) < Math.abs(best[0] - thumbSize) ? [size, ''] : best,
  )[0];

const row = (choice: MoreChoice, label: string, disabled = false): MuiContextMenuItem => ({
  id: JSON.stringify(choice),
  label,
  disabled,
});

const picked = (choice: MoreChoice, label: string, current: boolean): MuiContextMenuItem => ({
  ...row(choice, label),
  ...(current ? { icon: 'check' as const } : {}),
});

const action = (name: FolderAction, label: string, enabled = true): MuiContextMenuItem =>
  row({ kind: 'action', action: name }, label, !enabled);

function selectionRows(state: MoreState): MuiContextMenuEntry[] {
  if (!state.selecting && state.selectedCount === 0) return [];
  const all = state.allSelected
    ? row({ kind: 'select-none' }, 'Deselect all')
    : row({ kind: 'select-all' }, 'Select all');
  const chosen: MuiContextMenuEntry[] =
    state.selectedCount > 0
      ? [
          {
            id: 'flags',
            label: 'Flag',
            children: FLAGS.map(([flag, label]) => row({ kind: 'flag', flag }, label)),
          },
          action('copy-settings', 'Copy settings', state.settings.copy),
          action('paste-settings', 'Paste settings…', state.settings.paste),
          action('sync-settings', 'Sync settings…', state.settings.sync),
        ]
      : [];
  return [all, ...chosen, { divider: true }];
}

export function moreEntries(state: MoreState): MuiContextMenuEntry[] {
  return [
    ...selectionRows(state),
    action('open-folder', state.hasFsAccess ? 'Open folder…' : 'Import folder (read-only)…'),
    action('import-files', 'Import files…'),
    action('export-recipes', 'Export recipes…'),
    { divider: true },
    {
      id: 'filters',
      label: 'Show',
      children: FILTERS.map(([filter, label]) =>
        picked({ kind: 'filter', filter }, label, filter === state.filter),
      ),
    },
    {
      id: 'sorts',
      label: 'Sort by',
      children: SORTS.map(([sort, label]) =>
        picked({ kind: 'sort', sort }, label, sort === state.sort),
      ),
    },
    {
      id: 'sizes',
      label: 'Photo size',
      children: SIZES.map(([size, label]) =>
        picked({ kind: 'size', size }, label, size === nearestSize(state.thumbSize)),
      ),
    },
  ];
}

export const choiceOf = (id: string): MoreChoice => JSON.parse(id) as MoreChoice;
