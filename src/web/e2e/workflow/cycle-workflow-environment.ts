import { createApplication } from '@angular/platform-browser';
import { provideHttpClient, withFetch } from '@angular/common/http';
import { provideRouter } from '@angular/router';
import { provideHostedWorkspace } from '../../projects/maple-editor/src/lib/workspace/hosted-workspace.providers';
import { LibraryStateService } from '../../projects/maple-editor/src/lib/state/library-state.service';
import { FolderAccessService } from '../../projects/maple-editor/src/lib/folder-access/folder-access.service';
import { fsAccessSettleWrites } from '../../projects/maple-editor/src/lib/folder-access/fs-access-backend';
import { EditorStateService } from '../../projects/maple-editor/src/lib/editor/editor-state.service';
import { GpuLiveRenderGate } from '../../projects/maple-editor/src/lib/raw-pipeline/gpu-live-render.gate';
import { control } from './fixture-control';

export type CycleDeployment = 'Hosted';
interface Source {
  key: string;
}
export interface CycleSaved {
  xml: string;
  original: number[];
}
export async function cycleApplication(_deployment: CycleDeployment) {
  return createApplication({
    providers: [provideHostedWorkspace(), provideHttpClient(withFetch()), provideRouter([])],
  });
}

/** One owned RAW and sidecar persist through all 100 cycles; no test doubles. */
export async function cycleStorage(deployment: CycleDeployment, xml: string) {
  const source = await control<Source>('/workflow-fixture', { xml, synthetic: true });
  const original = (await control<CycleSaved>(`/workflow-fixture/${source.key}`)).original;
  const root = await navigator.storage.getDirectory();
  const name = 'maple-cycle-' + crypto.randomUUID();
  const native = await root.getDirectoryHandle(name, { create: true });
  const folder = { native, name, read: true, write: true };
  const bootstrap = await cycleApplication(deployment);
  try {
    const access = bootstrap.injector.get(FolderAccessService);
    await access.writeFile(folder, 'photo.dng', new Uint8Array(original));
    await access.writeFile(folder, 'photo.xmp', new TextEncoder().encode(xml));
    await access.settleWrites(folder);
  } finally {
    bootstrap.destroy();
  }
  return {
    original: new Uint8Array(original),
    async open() {
      const app = await cycleApplication(deployment);
      try {
        const library = app.injector.get(LibraryStateService);
        await library.openFolder(folder);
        const id = library.assets()[0]?.id;
        if (!id) throw Error('Cycle fixture did not load');
        library.focusedAssetId.set(id);
        const editor = app.injector.get(EditorStateService);
        editor.bind(id);
        app.injector.get(GpuLiveRenderGate).apply(false);
        return { app, library, editor, id };
      } catch (error) {
        app.destroy();
        throw error;
      }
    },
    async read(): Promise<CycleSaved> {
      const app = await cycleApplication(deployment);
      try {
        const access = app.injector.get(FolderAccessService);
        return {
          xml: new TextDecoder().decode(await access.readFile(folder, 'photo.xmp')),
          original: [...(await access.readFile(folder, 'photo.dng'))],
        };
      } finally {
        await app.injector.get(FolderAccessService).settleWrites(folder);
        app.destroy();
      }
    },
    async dispose() {
      await fsAccessSettleWrites(folder);
      await root.removeEntry(name, { recursive: true });
    },
  };
}
