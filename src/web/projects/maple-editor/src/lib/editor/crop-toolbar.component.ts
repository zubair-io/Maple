// crop-toolbar.component.ts — controls for the crop tool (#638).
//
// Shown in the editor's control stack (in place of the drag bar) while the Crop
// pill is armed: aspect-ratio presets, a straighten dial, and reset / done.
// The interactive crop rectangle itself lives in `CropOverlayComponent` over
// the canvas; this is the value/affordance strip beside it.
//
// The chrome is `mui-crop-toolbar`. This host owns the values: it lists the
// nine aspect presets, says which is selected and whether there is anything
// to reset, and turns each report into one undo step.

import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';

import { LibraryStateService } from '../state/library-state.service';
import { EditorStateService } from './editor-state.service';
import { CropSessionService } from '../components/crop-overlay/crop-session.service';
import { ImageCanvasService } from '../components/image-canvas/image-canvas.service';
import {
  ASPECT_PRESETS,
  type AspectId,
  resolveAspect,
} from '../components/crop-overlay/crop-aspect';
import { centeredCropForAspect } from '../components/crop-overlay/crop-geometry';
import { defaultCrop, isIdentityCrop } from '../models/adjustment-model';
import { MuiCropToolbarComponent } from '@maple-ui';
import type { MuiCropPreset } from '@maple-ui';

/** Straighten range in degrees (matches the reference renderer's ±45 band). */
const STRAIGHTEN_MIN = -45;
const STRAIGHTEN_MAX = 45;

@Component({
  selector: 'app-crop-toolbar',
  standalone: true,
  imports: [MuiCropToolbarComponent],
  templateUrl: './crop-toolbar.component.html',
  host: { class: 'block' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class CropToolbarComponent {
  private readonly library = inject(LibraryStateService);
  private readonly editor = inject(EditorStateService);
  private readonly canvas = inject(ImageCanvasService);
  protected readonly crop = inject(CropSessionService);

  protected readonly straightenMin = STRAIGHTEN_MIN;
  protected readonly straightenMax = STRAIGHTEN_MAX;

  private readonly model = computed(() => {
    const id = this.editor.imageId();
    return id ? this.library.adjustmentFor(id)() : null;
  });

  protected readonly angle = computed(() => this.model()?.crop.angle ?? 0);
  protected readonly canReset = computed(() => {
    const m = this.model();
    return m ? !isIdentityCrop(m.crop) : false;
  });

  protected readonly activeAspect = computed<AspectId>(() => this.crop.aspectId());
  protected readonly imageDimensions = computed(() => {
    const asset = this.library.focusedAsset();
    const native = this.canvas.nativeDimensions();
    const width = positiveDimension(asset?.width, native?.w);
    const height = positiveDimension(asset?.height, native?.h);
    return width && height ? { width, height } : null;
  });

  private aspectDisabled(id: AspectId): boolean {
    return id !== 'free' && this.imageDimensions() === null;
  }

  /** A fixed ratio is disabled until the image's dimensions are known,
   *  since there is nothing to snap it to. */
  protected readonly presets = computed<readonly MuiCropPreset[]>(() =>
    ASPECT_PRESETS.map((p) => ({
      id: p.id,
      label: p.label,
      disabled: this.aspectDisabled(p.id),
    })),
  );

  /** Select an aspect-ratio preset. `free` only unlocks; a fixed ratio snaps
   *  the crop to a centered rect of that ratio (preserving the angle). */
  protected onAspectChange(rawId: string): void {
    const id = rawId as AspectId;
    if (id === 'free') {
      this.crop.setAspect(id);
      return;
    }
    const id2 = this.editor.imageId();
    const a = this.library.focusedAsset();
    const m = this.model();
    if (!id2 || !a || !m) return;
    const dimensions = this.imageDimensions();
    if (!dimensions) return;
    const { width, height } = dimensions;
    this.crop.setAspect(id);
    const ratio = resolveAspect(this.crop.aspectPreset(), width, height);
    if (ratio == null) return;
    this.editor.commit('crop', 'Crop aspect');
    this.library.updateAdjustment(id2, {
      crop: centeredCropForAspect(ratio, width, height, m.crop.angle),
    });
    this.editor.endEdit();
  }

  /** One transaction per straighten drag (#2432): opened here, closed at
   * release by `onStraightenEnd`. */
  protected onStraightenStart(): void {
    this.editor.commit('crop', 'Straighten');
  }

  protected onStraightenEnd(): void {
    this.editor.endEdit();
  }

  protected onStraighten(angle: number): void {
    const id = this.editor.imageId();
    const m = this.model();
    if (!id || !m) return;
    const clamped = Math.min(STRAIGHTEN_MAX, Math.max(STRAIGHTEN_MIN, angle));
    this.library.updateAdjustment(id, { crop: { ...m.crop, angle: clamped } });
  }

  protected reset(): void {
    const id = this.editor.imageId();
    if (!id || !this.canReset()) return;
    this.editor.commit('crop', 'Reset crop');
    this.library.updateAdjustment(id, { crop: defaultCrop() });
    this.crop.setAspect('free');
    this.editor.endEdit();
  }

  /** Exit crop — re-arm Exposure so the canvas renders the cropped result. */
  protected done(): void {
    this.editor.armTool('exposure');
  }
}

function positiveDimension(primary?: number, fallback?: number): number | undefined {
  return primary != null && primary > 0 ? primary : fallback;
}
