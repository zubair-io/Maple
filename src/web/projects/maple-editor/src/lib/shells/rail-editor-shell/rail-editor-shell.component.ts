import { ChangeDetectionStrategy, Component, computed, signal } from '@angular/core';
import { MuiCommandMenuComponent, MuiSheetShellComponent } from '@maple-ui';
import {
  EditorPillComponent,
  type EditorMenuAction,
} from '../../components/editor/editor-pill.component';
import { EditorRailComponent } from '../../components/editor/editor-rail.component';
import {
  TuningPanelComponent,
  type TuningSurface,
} from '../../components/editor/tuning-panel.component';
import { ValueHudComponent } from '../../components/editor/value-hud.component';
import { ImageCanvasComponent } from '../../components/image-canvas/image-canvas.component';
import type { ToolGroup, ToolId } from '../../editor/tool-model';
import { WorkflowControlsComponent } from '../../editor/workflow-controls.component';
import { ExportDialogComponent } from '../../export/export-dialog.component';
import { InfoPanelComponent } from '../../info/info-panel.component';
import { EditorShellComponent } from '../editor-shell/editor-shell.component';

const SURFACES = { curve: 'curveOpen', presets: 'presetsOpen', scopes: 'scopesOpen' } as const;
/** Tools that hold the panel even when their own group is pressed again. */
const HOLDS_PANEL: ReadonlySet<ToolId> = new Set<ToolId>(['crop', 'mask', 'heal', 'noise']);

/** The Transit 5.4 editor: the photo has the screen, under one pill, a round
 * Close, a tool rail and one adjustments panel. A host opts in by routing to
 * it instead of `EditorShellComponent`, whose behaviour it shares. */
@Component({
  selector: 'rail-editor-shell',
  standalone: true,
  imports: [
    EditorPillComponent,
    EditorRailComponent,
    ExportDialogComponent,
    ImageCanvasComponent,
    InfoPanelComponent,
    MuiCommandMenuComponent,
    MuiSheetShellComponent,
    TuningPanelComponent,
    ValueHudComponent,
    WorkflowControlsComponent,
  ],
  templateUrl: './rail-editor-shell.component.html',
  styleUrl: './rail-editor-shell.component.scss',
  host: {
    'data-transit-theme': 'dark',
    '[class.folded]': 'folded()',
    '[class.quiet]': 'quiet()',
    '[class.dragging]': 'editorState.gestureActive() || scrubbing()',
  },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class RailEditorShellComponent extends EditorShellComponent {
  protected readonly folded = signal(false);
  protected readonly quiet = signal(false);
  protected readonly menuOpen = signal(false);
  protected readonly surface = computed<TuningSurface | null>(() => {
    if (this.curveOpen()) return 'curve';
    if (this.presetsOpen()) return 'presets';
    return this.scopesOpen() ? 'scopes' : null;
  });

  /** Pressing the open group again hides the panel. */
  protected openGroup(group: ToolGroup): void {
    const open =
      group === this.activeGroup() &&
      this.surface() === null &&
      !this.panelHeld() &&
      !this.covered();
    if (open) this.folded.set(true);
    else this.onGroupChange(group);
  }

  /** The rail, the number keys and the command menu all arm tools through
   * these two, so whatever is armed always comes into view. */
  override onGroupChange(group: ToolGroup): void {
    if (this.panelHeld()) {
      this.armSliders(group);
      return;
    }
    this.showPanel();
    super.onGroupChange(group);
  }

  override onToolChange(tool: ToolId): void {
    this.showPanel();
    super.onToolChange(tool);
  }

  protected openSurface(surface: TuningSurface): void {
    const reopen = this.surface() !== surface || this.covered();
    if (this.panelHeld()) this.armSliders('light');
    this.showPanel();
    this[SURFACES[surface]].set(reopen);
  }

  protected closeSurface(): void {
    Object.values(SURFACES).forEach((open) => this[open].set(false));
  }

  protected runMenu(action: EditorMenuAction, history: WorkflowControlsComponent): void {
    const run: Record<EditorMenuAction, () => void> = {
      redo: () => this.editorState.redo(),
      reset: () => this.onResetAll(),
      scopes: () => this.openSurface('scopes'),
      info: () => this.infoOpen.update((open) => !open),
      history: () => void history.open(),
      export: () => this.exportOpen.set(true),
      commands: () => this.onCommandMenuToggle(),
    };
    run[action]();
  }

  override onScopesPanelToggle(): void {
    this.openSurface('scopes');
  }

  override onKeydown(event: KeyboardEvent): void {
    if (this.ownsKey(event)) {
      event.preventDefault();
      return;
    }
    super.onKeydown(event);
  }

  /** Space hides everything over the photo; Escape and Tab bring it back.
   * Escape steps out of what is open before it closes the editor. */
  private ownsKey(event: KeyboardEvent): boolean {
    if (this.commandMenuOpen() || this.editorState.workflowBusy()) return false;
    if (event.key === 'Tab') this.quiet.set(false);
    if (event.key === ' ' && event.target === document.body) {
      this.quiet.update((quiet) => !quiet);
      return true;
    }
    if (event.key !== 'Escape') return false;
    const open = [this.menuOpen, this.quiet, this.infoOpen].find((state) => state());
    open?.set(false);
    return open !== undefined;
  }

  private panelHeld(): boolean {
    return HOLDS_PANEL.has(this.activeTool());
  }

  private covered(): boolean {
    return this.folded() || this.infoOpen();
  }

  private showPanel(): void {
    this.folded.set(false);
    this.infoOpen.set(false);
    this.closeSurface();
  }

  private armSliders(group: ToolGroup): void {
    const first = this.controlCard?.slidersFor(group)[0];
    if (first) this.onToolChange(first);
  }
}
