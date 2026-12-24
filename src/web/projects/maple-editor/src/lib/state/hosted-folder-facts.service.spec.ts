import { TestBed } from '@angular/core/testing';
import { beforeEach, describe, expect, it } from 'vitest';
import { FolderAccessService } from '../folder-access/folder-access.service';
import type { Asset } from '../models/asset';
import { HostedFolderFacts } from './hosted-folder-facts.service';
import { LibraryStore } from './library-store.service';

const asset = (id: string): Asset =>
  ({ id, filename: `${id}.dng`, folderId: 'f', flag: 'none', rating: 0 }) as unknown as Asset;
const file = (name: string, day: number, bytes = 4) =>
  new File([new Uint8Array(bytes)], name, { lastModified: new Date(2026, 2, day, 12).getTime() });
const opened = (id: string, getFile: () => Promise<File>) =>
  ({ id, entry: { name: `${id}.dng`, kind: 'file', getFile } }) as never;

describe('HostedFolderFacts', () => {
  let facts: HostedFolderFacts;
  let store: LibraryStore;
  const listings = new Map<unknown, { kind: string; name: string }[] | Error>();

  beforeEach(() => {
    listings.clear();
    TestBed.configureTestingModule({
      providers: [
        {
          provide: FolderAccessService,
          useValue: {
            listEntries: async (handle: unknown) => {
              const found = listings.get(handle);
              if (!found || found instanceof Error) throw found ?? new Error('gone');
              return found;
            },
          },
        },
      ],
    });
    facts = TestBed.inject(HostedFolderFacts);
    store = TestBed.inject(LibraryStore);
    store.assets.set([asset('a'), asset('b'), asset('c')]);
  });

  it('adds sizes and dates, and puts the photos in the order they were taken', async () => {
    const loading = facts.load(
      'f',
      [
        opened('a', async () => file('a.dng', 9)),
        opened('b', async () => file('b.dng', 7, 10)),
        opened('c', async () => Promise.reject(new Error('removed'))),
      ],
      [],
    );
    expect(facts.datesKnown('f')).toBe(false);
    await loading;
    expect(facts.datesKnown('f')).toBe(true);
    expect(store.assets().map((a) => [a.id, a.size])).toEqual([
      ['b', 10],
      ['a', 4],
      ['c', undefined],
    ]);
  });

  it('remembers a folder, so opening it again shows its days at once', async () => {
    const photos = [
      opened('a', async () => file('a.dng', 9)),
      opened('b', async () => file('b.dng', 7)),
    ];
    await facts.load('f', photos, []);
    expect(facts.recall([asset('a'), asset('b')]).map((a) => a.id)).toEqual(['b', 'a']);
    const again = facts.load('f', photos, []);
    expect(facts.datesKnown('f')).toBe(true);
    await again;
  });

  it('drops what it read for a folder that is no longer open', async () => {
    const first = facts.load('f', [opened('a', async () => file('a.dng', 9))], []);
    await Promise.all([first, facts.load('g', [], [])]);
    expect(store.assets()[0].size).toBeUndefined();
  });

  it('counts the photos in each sub-folder and skips one it cannot read', async () => {
    const [good, bad] = [{}, {}];
    listings.set(good, [
      { kind: 'file', name: 'one.dng' },
      { kind: 'file', name: 'notes.txt' },
      { kind: 'directory', name: 'more' },
    ]);
    listings.set(bad, new Error('denied'));
    store.gridFolders.set([
      { id: 'good', name: 'good', parentSourceId: 'f' },
      { id: 'bad', name: 'bad', parentSourceId: 'f' },
    ] as never);
    await facts.load('f', [], [
      { id: 'good', handle: good },
      { id: 'bad', handle: bad },
    ] as never);
    expect(store.gridFolders().map((folder) => folder.photoCount)).toEqual([1, undefined]);
  });
});
