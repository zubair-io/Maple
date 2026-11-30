import {
  cycleApplication,
  type CycleDeployment,
  type CycleSaved,
} from './cycle-workflow-environment';
import { control } from './fixture-control';
import { LibraryStateService } from '../../projects/maple-common/src/lib/state/library-state.service';
import { FolderAccessService } from '../../projects/maple-common/src/lib/folder-access/folder-access.service';
import { EditorStateService } from '../../projects/maple-common/src/lib/editor/editor-state.service';
import { GpuLiveRenderGate } from '../../projects/maple-common/src/lib/raw-pipeline/gpu-live-render.gate';

/** Two owned originals and real sidecars exercise cross-photo writes (#4103). */
export async function lensGestureStorage(deployment: CycleDeployment, xml: string) {
  const sources = await Promise.all(
    ['a', 'b'].map(() => control<{ key: string }>('/workflow-fixture', { xml, synthetic: true })),
  );
  const initial = await Promise.all(
    sources.map((source) => control<CycleSaved>(`/workflow-fixture/${source.key}`)),
  );
  const root = await navigator.storage.getDirectory();
  const name = 'maple-lens-gesture-' + crypto.randomUUID();
  const native = await root.getDirectoryHandle(name, { create: true });
  const folder = { native, name, read: true, write: true };
  const app = await cycleApplication(deployment);
  const access = app.injector.get(FolderAccessService);
  const library: LibraryStateService = app.injector.get(LibraryStateService);
  async function dispose() {
    // XMP settles first; any index work it schedules must drain afterwards.
    const xmp = await Promise.allSettled([library.flushPendingXmpWrites()]);
    const index = await Promise.allSettled([library.flushPendingIndexWrites()]);
    app.destroy();
    const removal = await Promise.allSettled([root.removeEntry(name, { recursive: true })]);
    const failures = [...xmp, ...index, ...removal].flatMap((result) =>
      result.status === 'rejected' ? [result.reason] : [],
    );
    if (failures.length > 0) throw new AggregateError(failures, 'Gesture storage cleanup failed');
  }
  try {
    for (const [index, letter] of ['a', 'b'].entries()) {
      await access.writeFile(folder, `${letter}.dng`, new Uint8Array(initial[index].original));
      await access.writeFile(folder, `${letter}.xmp`, new TextEncoder().encode(xml));
    }
    await library.openFolder(folder);
    const ids = ['a.dng', 'b.dng'].map(
      (filename) => library.assets().find((asset) => asset.filename === filename)?.id,
    );
    if (!ids[0] || !ids[1]) throw Error('Both lens fixtures must load');
    const editor = app.injector.get(EditorStateService);
    async function focus(id: string | null) {
      library.focusedAssetId.set(id);
      if (id) editor.bind(id);
    }
    await focus(ids[0]);
    app.injector.get(GpuLiveRenderGate).apply(false);
    return {
      app,
      library,
      editor,
      ids: ids as [string, string],
      focus,
      async read(index: number): Promise<CycleSaved> {
        const letter = index === 0 ? 'a' : 'b';
        return {
          xml: new TextDecoder().decode(await access.readFile(folder, `${letter}.xmp`)),
          original: [...(await access.readFile(folder, `${letter}.dng`))],
        };
      },
      initial,
      dispose,
    };
  } catch (error) {
    try {
      await dispose();
    } catch (cleanupError) {
      throw new AggregateError([error, cleanupError], 'Lens fixture setup and cleanup failed');
    }
    throw error;
  }
}
