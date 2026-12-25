// ControlCardComponent — floating flyout panel beside the tool dock (#1535).
//
// Tablet/desktop: fixed 300px column, vertically centred just left of the
// dock (see editor-shell.component.scss `.control-card-anchor`). Header is
// an accent group glyph + title (FlyoutSliderPanel parity) — the dock owns
// GROUP switching, so there is no group-chip row here. Sliders render as a
// single living-slider column for the active group.
//
// Sub-tool row (#1807 Task 4): HSL, B&W and Colour Grading have no single
// primary slider field, so they can't join SLIDER_TOOLS below. A Basic/…
// chip row shows for any group that has field-less tools (`showSubtools`)
// and swaps the body for content the shell projects in via
// `[cardBodySubParam]`/`[cardBodyGrade]` — this component never imports
// those panel components directly, so its own import list stays small.
// Group-parameterised (review correction, not the original design): Colour
// Grading's real group is Effects (`TOOLS_IN_GROUP.effects`), so a single
// Colour-only row containing Grade would hide itself the instant it's
// armed — arming it flips `activeGroup` to 'effects', off the row that
// launched it. So Colour gets `Basic · HSL · B&W`, Effects gets
// `Basic · Grade`, and Light/Detail get no row at all (see `SUBTOOLS`). The
// HSL chip drops out of Colour's row while Black & White is On (#276) — see
// `blackWhiteOn`/`subtools()` — since HSL's 24 sliders are inert then.
//
// Phone (#1807 Task 5 — CARD editor): the horizontal tool dock still owns
// group selection; the card itself is always visible, stacked directly
// above the dock (`EditorShellComponent`'s `.phone-card-anchor`) — same as
// tablet/desktop, just full-width instead of a fixed 300px column. There is
// no closeable-flyout state here any more.
//
// Reset button in header zeroes the visible group.
// Per-slider double-click zeroes that one slider (handled via resetRequest).

import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  inject,
  input,
  output,
} from '@angular/core';
import { MuiLivingSliderComponent, type MuiSliderFeedback } from '@maple-ui';
import { ProfileSectionComponent } from './profile-section.component';
import { MapleIconComponent, type MapleIconName } from '@maple-ui';
import {
  type ToolGroup,
  type ToolId,
  TOOL_GROUP_DISPLAY,
  TOOL_DISPLAY,
  displayRange,
  fieldFor,
  defaultDisplayValue,
  isWired,
} from '../../editor/tool-model';
import { manualAdjustmentPatch } from '../../editor/editor-state.wb-sample';
import { EditorStateService } from '../../editor/editor-state.service';
import { LibraryStateService } from '../../state/library-state.service';
import { gradientFor } from '../develop/gradient-catalog';
import { defaultGeneratedAdjustmentModel } from '../../generated/adjustment-model.generated';
import type { AdjustmentModel } from '../../models/adjustment-model';
import { subParamsFor } from '../../editor/tool-sub-param';

/** Tools shown as sliders in the control card (excludes crop/presets/hsl/
 *  bwMix — bwMix (#276) has no single primary drag-bar field, same reason
 *  as hsl: it surfaces the toggle + 8 gray-mixer sub-params via its own
 *  panel instead). */
const SLIDER_TOOLS: Partial<Record<ToolGroup, readonly ToolId[]>> = {
  light: ['exposure', 'brightness', 'contrast', 'highlights', 'shadows', 'whites', 'blacks'],
  color: ['temp', 'tint', 'vibrance', 'saturation', 'richness'],
  effects: ['clarity', 'texture', 'dehaze', 'vignette', 'grain'],
  detail: ['sharpen', 'noise', 'colorNR'],
};

/** Add the Effects sub-tools omitted from the single-slider card list. */
function addEffectsSubtoolDefaults(patch: Partial<AdjustmentModel>): void {
  const defaults = defaultGeneratedAdjustmentModel();
  for (const tool of ['vignette', 'grain', 'colorGrade'] as const) {
    for (const sub of subParamsFor(tool)) {
      (patch as Record<string, number>)[sub.field] = defaults[sub.field];
    }
  }
  patch.colorGradeBlending = defaults.colorGradeBlending;
  patch.colorGradeShadowEdge = defaults.colorGradeShadowEdge;
  patch.colorGradeHighlightEdge = defaults.colorGradeHighlightEdge;
  patch.filmLook = defaults.filmLook;
  patch.filmStrength = defaults.filmStrength;
}

function addColorSubtoolDefaults(patch: Partial<AdjustmentModel>): void {
  const defaults = defaultGeneratedAdjustmentModel();
  for (const tool of ['hsl', 'bwMix'] as const) {
    for (const sub of subParamsFor(tool)) {
      (patch as Record<string, number>)[sub.field] = defaults[sub.field];
    }
  }
  patch.colorCurveHueVsHue = { points: [] };
  patch.colorCurveHueVsSat = { points: [] };
  patch.colorCurveHueVsLuma = { points: [] };
  patch.colorCurveLumaVsSat = { points: [] };
  patch.colorCurveSatVsSat = { points: [] };
  patch.colorCurveSatVsLuma = { points: [] };
}

/** A sub-tool row entry: `id` is the `ToolId` it arms, `null` for Basic —
 *  the group's plain sliders. */
interface Subtool {
  readonly id: ToolId | null;
  readonly label: string;
}

/** Field-less tools that need their own row instead of a slider, by the
 *  group each genuinely belongs to (`groupOf` / `TOOLS_IN_GROUP` in
 *  tool-model.ts) — NOT by which group's sliders they're conceptually
 *  "about". Colour Grading reads as a colour tool but its real group is
 *  Effects, so it lives in the Effects row, not Colour's. Groups absent
 *  here (Light, Detail) have no field-less tools and get no row. Mirrors
 *  the tools Apple's Card variant cannot reach at all (ToolDock.swift has no
 *  button for any of them). */
const SUBTOOLS: Partial<Record<ToolGroup, readonly Subtool[]>> = {
  color: [
    { id: null, label: 'Basic' },
    { id: 'hsl', label: 'HSL' },
    { id: 'bwMix', label: 'B&W' },
  ],
  effects: [
    { id: null, label: 'Basic' },
    { id: 'colorGrade', label: 'Grade' },
    { id: 'filmLook', label: 'Film' },
  ],
  // Lens Corrections (#2231) has no single primary drag-bar field — same
  // reason as colorGrade/filmLook above — so Detail gains a row too.
  // Geometry (#3410) joins that row for the same reason: seven
  // `crs:Perspective*` sliders and no single primary drag-bar field.
  // Deconv (#3414) joins it for a different reason: capture sharpening DOES
  // have a primary field, but both its fields are decode-product ones that
  // must commit on gesture release. The card's own slider grid writes the
  // model on every tick (`onSliderChange`), which would re-develop the whole
  // decode prefix per pointer sample, so Deconv is reached through the shared
  // sub-param surface (chip row + drag bar) instead — that path honours
  // `commitOnRelease`.
  detail: [
    { id: null, label: 'Basic' },
    { id: 'captureSharpen', label: 'Deconv' },
    { id: 'lensCorrections', label: 'Lens' },
    { id: 'geometry', label: 'Geometry' },
  ],
};

@Component({
  selector: 'pro-control-card',
  standalone: true,
  imports: [MuiLivingSliderComponent, MapleIconComponent, ProfileSectionComponent],
  templateUrl: './control-card.component.html',
  host: { class: 'block' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ControlCardComponent {
  private editorState = inject(EditorStateService);
  private libraryState = inject(LibraryStateService);

  // ── Inputs ────────────────────────────────────────────────────────────
  /** Currently active tool group. */
  activeGroup = input.required<ToolGroup>();
  /** Armed tool — drives which sub-tool chip reads active. */
  activeTool = input<ToolId | null>(null);
  /** True while Black & White is On (#276) — filters the HSL chip out of
   *  the Colour sub-tool row: HSL's 24 sliders are inert while B&W drives
   *  the same 8-band Oklab stage instead. Restores #276's dock-hiding
   *  behaviour, which moved here once HSL/B&W stopped being dock entries and
   *  became sub-tool chips instead (#1807 Task 4 review — the chip used to
   *  be offered unconditionally, so tapping it while B&W was On visibly
   *  flickered the panel body before the shell's safety-net effect bounced
   *  back to bwMix). */
  blackWhiteOn = input<boolean>(false);

  // ── Outputs ───────────────────────────────────────────────────────────
  /**
   * No longer fired by a group chip — that row is gone; the dock owns group
   * switching. Re-armed one step removed: the "Basic" entry of the sub-tool
   * row (`onSubtoolClick`, any group with field-less tools — Colour or
   * Effects) emits this to re-arm the group itself, but only when a plain
   * slider is already armed there (see `onSubtoolClick`).
   */
  groupChange = output<ToolGroup>();
  /** Fired when the user picks a sub-tool chip (HSL / B&W / Grade). */
  toolChange = output<ToolId>();

  // ── Data helpers ──────────────────────────────────────────────────────
  groupLabel(g: ToolGroup): string {
    return TOOL_GROUP_DISPLAY[g];
  }

  /** Accent glyph beside the group title — same icon the dock's group button
   *  uses, so the panel header and the dock entry read as the same object.
   *  Typed as the icon-name union `maple-icon` itself accepts, so the
   *  template can bind `[name]` directly without an `$any` escape hatch. */
  groupIcon(group: ToolGroup): MapleIconName {
    const icons: Record<ToolGroup, MapleIconName> = {
      light: 'tool-exposure',
      color: 'tool-tint',
      effects: 'tool-vignette',
      detail: 'tool-sharpen',
    };
    return icons[group];
  }

  /** Tools that appear as sliders for a given group. */
  slidersFor(group: ToolGroup): readonly ToolId[] {
    return SLIDER_TOOLS[group] ?? [];
  }

  /** Sub-tool chips for the active group, or empty when it has none
   *  (Light/Detail). Filters out the HSL chip while Black & White is On
   *  (#276) — see `blackWhiteOn` above. */
  readonly subtools = computed<readonly Subtool[]>(() => {
    const all = SUBTOOLS[this.activeGroup()] ?? [];
    return this.blackWhiteOn() ? all.filter((s) => s.id !== 'hsl') : all;
  });

  /** Sub-tool row shows only for a group that has field-less tools. */
  readonly showSubtools = computed<boolean>(() => this.subtools().length > 0);

  /** Whether `id` (or Basic, for `null`) is the armed field-less tool for
   *  the active group's row — shared by the template highlight and by
   *  `onSubtoolClick`'s own escape check below. */
  private isArmedSubtool(id: ToolId | null): boolean {
    return this.subtools().some((s) => s.id !== null && s.id === id);
  }

  isSubtoolActive(id: ToolId | null): boolean {
    const armed = this.activeTool();
    return id === null ? !this.isArmedSubtool(armed) : id === armed;
  }

  /** Mutually-exclusive color/border/weight quadruple for a sub-tool
   * chip's active state (Tailwind port #3071) — `subtool-chip--active`
   * kept bare (asserted via `classList.contains` in
   * control-card.component.spec.ts), folded into one computed string
   * alongside the color/border/weight it drives, rather than a base class
   * plus a conditional add-on. */
  protected subtoolChipClass(active: boolean): string {
    const base =
      'subtool-chip shrink-0 cursor-pointer rounded-[20px] border-[0.5px] px-[11px] py-[3px] text-[11px] transition-[background,border-color] duration-[120ms] ease-out focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[color:var(--pro-accent)]';
    return active
      ? `${base} subtool-chip--active border-[color:var(--pro-accent)] bg-[color:var(--pro-accent-28)] font-semibold text-[color:var(--pro-accent)]`
      : `${base} border-[color:var(--pro-border)] bg-transparent text-[color:var(--pro-text-muted)]`;
  }

  onSubtoolClick(id: ToolId | null): void {
    if (id !== null) {
      // The others arm directly, exactly as their former dock buttons did.
      this.toolChange.emit(id);
      return;
    }
    // Basic re-arms the group, which arms its first slider tool — but
    // `groupChange` alone only does that when a DIFFERENT group was
    // previously armed. `EditorStateService.armGroup` deliberately RETAINS
    // the currently-armed tool when the group doesn't change (see its
    // 'retains tool when arming the same group' spec) — the right behavior
    // for the dock's own group buttons (re-tapping Color shouldn't reset you
    // off Saturation), but every sub-tool in `subtools()` already belongs to
    // the active group, so that retain rule would otherwise leave Basic a
    // permanent no-op exactly when it's needed: escaping HSL/bwMix/Grade
    // back to plain sliders. Arm the group's first slider tool directly in
    // that case; otherwise a plain slider is already armed, so just
    // re-affirm the group (also emitted from a plain-slider tap so
    // `groupChange` stays live for callers other than the escape case
    // above).
    const firstSlider = this.slidersFor(this.activeGroup())[0];
    if (this.isArmedSubtool(this.activeTool()) && firstSlider) this.toolChange.emit(firstSlider);
    else this.groupChange.emit(this.activeGroup());
  }

  /** Current adjustment model for the focused asset. */
  readonly currentAdj = computed<AdjustmentModel | null>(() => {
    const id = this.libraryState.focusedAssetId();
    if (!id) return null;
    return this.libraryState.adjustmentFor(id)();
  });

  valueFor(tool: ToolId): number {
    const adj = this.currentAdj();
    if (!adj) return defaultDisplayValue(tool);
    const field = fieldFor(tool);
    if (!field) return defaultDisplayValue(tool);
    return adj[field] as number;
  }

  minFor(tool: ToolId): number {
    return displayRange(tool)?.[0] ?? -100;
  }

  maxFor(tool: ToolId): number {
    return displayRange(tool)?.[1] ?? 100;
  }

  defaultFor(tool: ToolId): number {
    return defaultDisplayValue(tool);
  }

  labelFor(tool: ToolId): string {
    return TOOL_DISPLAY[tool];
  }

  gradientFor(tool: ToolId): string {
    return gradientFor(tool, null);
  }

  bipolarFor(tool: ToolId): boolean {
    const r = displayRange(tool);
    if (!r) return false;
    // Bipolar if range is symmetric around zero: lo === -hi
    return r[0] === -r[1];
  }

  // ── Value edits ───────────────────────────────────────────────────────

  /**
   * Gesture-boundary handler (#2411): `LivingSliderComponent` fires
   * `dragStart` once — before its first `valueChange` tick, whether the
   * gesture is a pointer drag or a held arrow key — so this is the single
   * place to snapshot the pre-edit value onto the undo stack. Mirrors
   * `DragBarComponent.onPointerDown`'s `commit()` call for the drag-bar
   * control. `onSliderChange` below must NOT also commit — it runs once per
   * tick, and one undo entry per gesture (not per tick) is the whole point.
   */
  onSliderDragStart(tool: ToolId): void {
    const id = this.libraryState.focusedAssetId();
    if (!id || !isWired(tool)) return;
    this.dragAssetId = id;
    this.activeGestures.add(tool);
    if (tool === 'noise') {
      this.pendingNoisePanel = false;
      this.armCountAtNoiseStart = this.editorState.toolArmCount;
    }
    this.editorState.commit('adjustment', this.labelFor(tool));
    // Marks the gesture for the command router (#2450): navigation is
    // refused while a drag is in flight, so the ticks below can never be
    // applied to a different asset than the one the drag started on.
    this.editorState.beginGesture();
  }

  /** Asset the current slider drag started on (`null` between drags). A
   *  tick whose focused asset differs is dropped rather than written to
   *  the wrong image (#2450 — the router already refuses keyboard
   *  navigation mid-drag; this covers a filmstrip tap from a second
   *  pointer). */
  private dragAssetId: string | null = null;
  private readonly activeGestures = new Set<ToolId>();
  private pendingNoisePanel = false;
  private armCountAtNoiseStart = 0;
  private destroyed = false;

  constructor() {
    inject(DestroyRef).onDestroy(() => (this.destroyed = true));
  }

  onSliderDragEnd(tool: ToolId): void {
    const assetId = this.dragAssetId;
    this.activeGestures.delete(tool);
    if (this.activeGestures.size === 0) {
      this.dragAssetId = null;
      this.editorState.endGesture();
    }
    if (tool !== 'noise') return;
    const pendingNoisePanel = this.pendingNoisePanel;
    this.pendingNoisePanel = false;
    if (!pendingNoisePanel || this.editorState.toolArmCount !== this.armCountAtNoiseStart) return;
    // #4352: arming Noise removes this card, so it waits for release/cancel.
    // A microtask lets a mid-gesture panel open (which tears this card down
    // and cancels the slider) finish first; that user choice then wins.
    queueMicrotask(() => {
      const idle = this.activeGestures.size === 0;
      if (!this.destroyed && idle && assetId === this.libraryState.focusedAssetId())
        this.editorState.armTool('noise');
    });
  }

  onSliderChange(tool: ToolId, value: number): void {
    const current = this.currentAdj();
    if (!current) return;
    const id = this.libraryState.focusedAssetId();
    if (!id || !isWired(tool)) return;
    if (this.dragAssetId !== null && this.dragAssetId !== id) return;
    const field = fieldFor(tool);
    if (!field) return;
    // Arm the tool being dragged, mirroring Apple's `LivingSliderRow` (#1876)
    // so the value chip and the sub-param panel follow the active slider.
    // On web this is also what makes a multi-param tool's extra tiers
    // reachable — the Noise pill's Deep / Prefilter (#1153).
    this.armForChange(tool);
    this.libraryState.updateAdjustment(id, manualAdjustmentPatch({ [field]: value }, current));
  }

  private armForChange(tool: ToolId): void {
    if (tool === 'noise' && this.activeGestures.has('noise')) this.pendingNoisePanel = true;
    else if (this.editorState.armedTool() !== tool) this.editorState.armTool(tool);
  }

  onSliderReset(tool: ToolId): void {
    const current = this.currentAdj();
    if (!current) return;
    const id = this.libraryState.focusedAssetId();
    if (!id || !isWired(tool)) return;
    const field = fieldFor(tool);
    if (!field) return;
    this.editorState.commit();
    this.libraryState.updateAdjustment(
      id,
      manualAdjustmentPatch({ [field]: defaultDisplayValue(tool) }, current),
    );
    this.editorState.haptic('reset');
  }

  /** Crossing the default and reaching an end of the range feel the same on
   *  a slider as on the drag bar. A reset plays its own haptic above. */
  onSliderFeedback(moment: MuiSliderFeedback): void {
    if (moment === 'notch') this.editorState.haptic('zero-cross');
    else if (moment === 'limit') this.editorState.haptic('extreme');
    else this.editorState.haptic('switch');
  }

  /** Reset all adjustments in the active group. */
  resetGroup(): void {
    const current = this.currentAdj();
    if (!current) return;
    const id = this.libraryState.focusedAssetId();
    if (!id) return;
    const group = this.activeGroup();
    if (this.slidersFor(group).length === 0) return;
    this.editorState.commit();
    const patch = this.groupDefaults(group);
    this.libraryState.updateAdjustment(id, manualAdjustmentPatch(patch, current));
    this.editorState.haptic('reset');
  }

  /** Every field `resetGroup` writes for a group, at its default. */
  protected groupDefaults(group: ToolGroup): Partial<AdjustmentModel> {
    const sliders = this.slidersFor(group).flatMap((tool) => {
      const field = fieldFor(tool);
      return field ? [[field, defaultDisplayValue(tool)]] : [];
    });
    const patch: Partial<AdjustmentModel> = Object.fromEntries(sliders);
    if (group === 'color') addColorSubtoolDefaults(patch);
    if (group === 'effects') addEffectsSubtoolDefaults(patch);
    return patch;
  }
}
