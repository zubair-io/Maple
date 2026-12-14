// ThumbLoadQueue.setWanted — visible-first ordering of queued loads (#6465).

import { describe, it, expect } from 'vitest';
import { ThumbLoadQueue } from './library-cache.thumb-queue';

function gatedQueue(bound: number): {
  queue: ThumbLoadQueue;
  started: string[];
  enqueue: (id: string) => void;
  finishFirst: () => Promise<void>;
} {
  const queue = new ThumbLoadQueue(() => bound);
  const started: string[] = [];
  const gates: Array<() => void> = [];
  const enqueue = (id: string): void => {
    void queue.enqueue(id, () => {
      started.push(id);
      return new Promise<void>((resolve) => gates.push(resolve));
    });
  };
  const finishFirst = async (): Promise<void> => {
    gates.shift()!();
    await Promise.resolve();
    await Promise.resolve();
  };
  return { queue, started, enqueue, finishFirst };
}

describe('ThumbLoadQueue.setWanted', () => {
  it('starts the best-ranked queued load first', async () => {
    const { queue, started, enqueue, finishFirst } = gatedQueue(1);
    ['busy', 'below', 'onscreen', 'ahead'].forEach(enqueue);
    queue.setWanted(['onscreen', 'ahead', 'below']);

    await finishFirst();
    await finishFirst();
    await finishFirst();

    expect(started).toEqual(['busy', 'onscreen', 'ahead', 'below']);
  });

  it('runs loads nobody ranked after ranked ones, in arrival order', async () => {
    const { queue, started, enqueue, finishFirst } = gatedQueue(1);
    ['busy', 'filmstrip-a', 'filmstrip-b', 'grid'].forEach(enqueue);
    queue.setWanted(['grid']);

    await finishFirst();
    await finishFirst();
    await finishFirst();

    expect(started).toEqual(['busy', 'grid', 'filmstrip-a', 'filmstrip-b']);
  });

  it('applies a ranking published before the tile mounted', async () => {
    const { queue, started, enqueue, finishFirst } = gatedQueue(1);
    queue.setWanted(['late']);
    ['busy', 'early', 'late'].forEach(enqueue);

    await finishFirst();

    expect(started).toEqual(['busy', 'late']);
  });

  it('a new ranking replaces the old one', async () => {
    const { queue, started, enqueue, finishFirst } = gatedQueue(1);
    ['busy', 'a', 'b'].forEach(enqueue);
    queue.setWanted(['a', 'b']);
    queue.setWanted(['b']);

    await finishFirst();
    await finishFirst();

    expect(started).toEqual(['busy', 'b', 'a']);
  });

  it('never drops work: every queued load still runs', async () => {
    const { queue, started, enqueue, finishFirst } = gatedQueue(2);
    ['x', 'y', 'z', 'w'].forEach(enqueue);
    queue.setWanted([]);

    await finishFirst();
    await finishFirst();

    expect(started.sort()).toEqual(['w', 'x', 'y', 'z']);
    expect(queue.depth).toBe(0);
  });
});
