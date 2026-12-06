import type { MuiContextMenuEntry, MuiContextMenuItem } from '@maple-ui';
import type { AssetId } from '../../models/asset';
import type { SidebarEntry } from '../../models/folder';
import type { DragMoveCapability } from '../../workspace/capabilities/drag-move-capability';

const MOVE_PREFIX = 'move-to:';

/** The right-click menu's "Move to ▸" row: the same folders a drag from the
 * grid can drop on, moved with the same `DragMoveCapability`. Without a
 * move capability (Hosted) there is no row. */
export class AssetMoveMenu {
  constructor(
    private readonly dragMove: DragMoveCapability,
    private readonly tree: () => readonly SidebarEntry[],
    private readonly currentFolderId: () => string,
  ) {}

  entry(): MuiContextMenuItem | null {
    if (!this.dragMove.available()) return null;
    const source = this.currentFolderId();
    const children: MuiContextMenuEntry[] = moveTargets(this.tree()).map(({ node, label }) => ({
      id: MOVE_PREFIX + node.id,
      label,
      icon: 'folder',
      disabled: this.dragMove.dropDisabledReason(node, source) !== null,
    }));
    if (children.length === 0) return null;
    return { id: 'move-to', label: 'Move to', icon: 'folder', children };
  }

  /** Runs `id` when it is one of this row's folders; false otherwise. */
  run(id: string, assetIds: AssetId[]): boolean {
    if (!id.startsWith(MOVE_PREFIX)) return false;
    const target = moveTargets(this.tree()).find(
      ({ node }) => node.id === id.slice(MOVE_PREFIX.length),
    );
    if (target && assetIds.length > 0) {
      this.dragMove.beginMove(assetIds, this.currentFolderId(), target.node, 'move');
    }
    return true;
  }
}

/** Every folder in the sidebar tree that has been loaded, depth first. A
 * nested folder is labelled with its parents ("2026 / Kyoto") so two folders
 * with the same name can be told apart. */
function moveTargets(
  entries: readonly SidebarEntry[],
  parents: readonly string[] = [],
): { node: SidebarEntry; label: string }[] {
  return entries.flatMap((node) => {
    if (node.kind === 'section') return moveTargets(node.children ?? [], parents);
    if (node.kind !== 'folder') return [];
    const path = [...parents, node.label];
    return [{ node, label: path.join(' / ') }, ...moveTargets(node.children ?? [], path)];
  });
}
