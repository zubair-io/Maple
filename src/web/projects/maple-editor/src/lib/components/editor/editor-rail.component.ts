import { ChangeDetectionStrategy, Component, computed, signal } from '@angular/core';
import {
  MuiContextMenuComponent,
  MapleIconComponent,
  type MapleIconName,
  type MuiContextMenuItem,
  type MuiToolDockEntry,
  type MuiToolDockItem,
} from '@maple-ui';
import { ToolDockComponent } from './tool-dock.component';

/** The five tools the rail shows, with the glyph each one has in Transit.
 * Every other dock entry opens from More. */
const RAIL_ICONS: Readonly<Record<string, MapleIconName>> = {
  light: 'tool-exposure',
  color: 'droplet',
  effects: 'spark',
  detail: 'crosshair',
  crop: 'tool-crop',
};

function isTool(entry: MuiToolDockEntry): entry is MuiToolDockItem {
  return !entry.divider;
}

/** Transit's tool rail: the same tools and outputs as the tool dock, drawn as
 * Light, Color, Effects, Detail, Crop and More. */
@Component({
  selector: 'editor-rail',
  standalone: true,
  imports: [MuiContextMenuComponent, MapleIconComponent],
  templateUrl: './editor-rail.component.html',
  styleUrl: './editor-rail.component.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class EditorRailComponent extends ToolDockComponent {
  protected readonly moreOpen = signal(false);

  private readonly tools = computed(() => this.dockEntries().filter(isTool));
  private readonly extras = computed(() => this.tools().filter(({ id }) => !(id in RAIL_ICONS)));

  /** An extra that is not one of the open group's own tools takes the panel
   * over, so the rail must not also show that group as the open one. */
  protected readonly extraOpen = computed(() => this.extras().some(({ selected }) => selected));
  protected readonly extraChanged = computed(() => this.extras().some(({ modified }) => modified));
  protected readonly main = computed(() =>
    this.tools()
      .filter(({ id }) => id in RAIL_ICONS)
      .map((tool) => ({
        ...tool,
        icon: RAIL_ICONS[tool.id],
        selected: tool.selected && !this.extraOpen(),
      })),
  );
  protected readonly entries = computed<readonly MuiContextMenuItem[]>(() =>
    this.extras().map(({ id, label, icon }) => ({ id, label, icon })),
  );

  protected choose(id: string): void {
    this.moreOpen.set(false);
    this.onDockToolSelected(id);
  }
}
