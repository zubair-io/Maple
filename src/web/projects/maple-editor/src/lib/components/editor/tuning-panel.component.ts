import { NgTemplateOutlet } from '@angular/common';
import { ChangeDetectionStrategy, Component, computed, input, output, signal } from '@angular/core';
import {
  MuiDragBarComponent,
  MuiIconComponent,
  MuiLivingSliderComponent,
  MuiToggleComponent,
} from '@maple-ui';
import { CropToolbarComponent } from '../../editor/crop-toolbar.component';
import { DragBarComponent } from '../../editor/drag-bar.component';
import { PresetsPanelComponent } from '../../editor/presets/presets-panel.component';
import { SubParamRowComponent } from '../../editor/sub-param-row.component';
import { TOOL_DISPLAY, fieldFor, type ToolGroup, type ToolId } from '../../editor/tool-model';
import { ValueChipComponent } from '../../editor/value-chip.component';
import { isIdentityToneCurve, isToneCurveValue } from '../../models/adjustment-model';
import { isAsShotField } from '../../models/partial-white-balance';
import { ColorCurvesRibbonComponent } from '../develop/color-curves-ribbon.component';
import { ColorGradingPanelComponent } from '../develop/color-grading-panel.component';
import { ToneCurveComponent } from '../develop/tone-curve.component';
import { WbPadComponent } from '../develop/wb-pad.component';
import { MaskPanelComponent } from '../mask-panel/mask-panel.component';
import { RetouchPanelComponent } from '../retouch-panel/retouch-panel.component';
import { ScopesPanelComponent } from '../scopes/scopes-panel.component';
import { compactEditor } from './compact-editor';
import { ControlCardComponent } from './control-card.component';
import { DemosaicPanelComponent } from './demosaic-panel.component';
import { FilmPanelComponent } from './film-panel.component';
import { GeometryPanelComponent } from './geometry-panel.component';
import { LensCorrectionsPanelComponent } from './lens-corrections-panel.component';
import { ProfileSectionComponent } from './profile-section.component';

export type TuningSurface = 'curve' | 'presets' | 'scopes';

const SURFACE_TITLE: Record<TuningSurface, string> = {
  curve: 'Tone Curve',
  presets: 'Presets',
  scopes: 'Scopes',
};

const SETUP_LABEL: Partial<Record<ToolGroup, string>> = { color: 'Profile', detail: 'Demosaic' };

/** Armed tools that have the whole panel, without their group's sliders. */
const TAKEOVER: ReadonlySet<ToolId> = new Set<ToolId>(['crop', 'mask', 'heal']);
/** Armed tools that take the place of their group's sliders. */
const BODIES: ReadonlySet<ToolId> = new Set<ToolId>([
  'hsl',
  'bwMix',
  'captureSharpen',
  'colorGrade',
  'filmLook',
  'lensCorrections',
  'geometry',
]);

/** Transit's adjustments panel. It edits exactly as the control card does;
 * every tool opens here, and small screens get one ruler for the sliders. */
@Component({
  selector: 'editor-tuning-panel',
  standalone: true,
  imports: [
    NgTemplateOutlet,
    MuiDragBarComponent,
    MuiIconComponent,
    MuiLivingSliderComponent,
    MuiToggleComponent,
    ColorCurvesRibbonComponent,
    ColorGradingPanelComponent,
    CropToolbarComponent,
    DemosaicPanelComponent,
    DragBarComponent,
    FilmPanelComponent,
    GeometryPanelComponent,
    LensCorrectionsPanelComponent,
    MaskPanelComponent,
    PresetsPanelComponent,
    ProfileSectionComponent,
    RetouchPanelComponent,
    ScopesPanelComponent,
    SubParamRowComponent,
    ToneCurveComponent,
    ValueChipComponent,
    WbPadComponent,
  ],
  providers: [{ provide: ControlCardComponent, useExisting: TuningPanelComponent }],
  templateUrl: './tuning-panel.component.html',
  styleUrl: './tuning-panel.component.scss',
  host: { '[class.compact]': 'compact()', '[class.dragging]': 'dragged() !== null' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TuningPanelComponent extends ControlCardComponent {
  readonly surface = input<TuningSurface | null>(null);
  readonly collapse = output<void>();
  readonly surfaceClosed = output<void>();
  readonly blackWhiteToggle = output<void>();

  protected readonly compact = compactEditor();
  protected readonly dragged = signal<ToolId | null>(null);

  /** What fills the panel: an open surface, a tool with its own controls, or
   * the group's sliders. */
  protected readonly body = computed<TuningSurface | ToolId | 'sliders'>(() => {
    const surface = this.surface();
    if (surface) return surface;
    const tool = this.activeTool();
    return tool && (TAKEOVER.has(tool) || BODIES.has(tool)) ? tool : 'sliders';
  });
  protected readonly inGroup = computed(() => {
    const body = this.body();
    return body === 'sliders' || BODIES.has(body as ToolId);
  });
  protected readonly title = computed(() => {
    const surface = this.surface();
    if (surface) return SURFACE_TITLE[surface];
    return this.inGroup()
      ? this.groupLabel(this.activeGroup())
      : TOOL_DISPLAY[this.body() as ToolId];
  });

  /** Choices a group has besides its sliders. The desktop panel shows them
   * under the sliders; small screens open them from the sub-tool row. */
  protected readonly setupLabel = computed(() => SETUP_LABEL[this.activeGroup()] ?? null);
  private readonly setupFor = signal<ToolGroup | null>(null);
  protected readonly setupOpen = computed(
    () => this.compact() && this.body() === 'sliders' && this.setupFor() === this.activeGroup(),
  );

  protected readonly groupChanged = computed(() => {
    const current = this.currentAdj();
    if (!current) return false;
    return Object.entries(this.groupDefaults(this.activeGroup())).some(([name, value]) => {
      const field = name as keyof typeof current;
      const now = current[field];
      if (isToneCurveValue(now)) return !isIdentityToneCurve(now);
      return now !== value && !isAsShotField(current, field);
    });
  });

  /** The slider the ruler moves: the armed one, or the group's first. */
  protected readonly picked = computed<ToolId>(() => {
    const sliders = this.slidersFor(this.activeGroup());
    const armed = this.activeTool();
    return armed && sliders.includes(armed) ? armed : sliders[0];
  });

  /** What the ruler moves. A drag keeps the slider it started on, even when
   * another one is picked before the finger lifts. */
  protected readonly ruled = computed<ToolId>(() => this.dragged() ?? this.picked());

  protected openSubtool(id: ToolId | null): void {
    this.setupFor.set(null);
    this.onSubtoolClick(id);
  }

  protected openSetup(): void {
    this.onSubtoolClick(null);
    this.setupFor.set(this.activeGroup());
  }

  protected readout(tool: ToolId): string | null {
    const value = this.valueFor(tool);
    if (tool === 'temp') return `${Math.round(value)} K`;
    if (tool !== 'exposure' || Math.abs(value) < 0.005) return null;
    return `${value > 0 ? '+' : ''}${value.toFixed(2)} EV`;
  }

  /** A readout for a name on the ruler, which has no slider to format it. */
  protected chipReadout(tool: ToolId): string {
    const formatted = this.readout(tool);
    if (formatted) return formatted;
    const value = Math.round(this.valueFor(tool));
    return value > 0 ? `+${value}` : `${value}`;
  }

  protected changed(tool: ToolId): boolean {
    const current = this.currentAdj();
    const field = fieldFor(tool);
    if (current && field && isAsShotField(current, field)) return false;
    return Math.abs(this.valueFor(tool) - this.defaultFor(tool)) > 1e-6;
  }

  override onSliderDragStart(tool: ToolId): void {
    this.dragged.set(tool);
    super.onSliderDragStart(tool);
  }

  override onSliderDragEnd(tool: ToolId): void {
    this.dragged.set(null);
    super.onSliderDragEnd(tool);
  }
}
