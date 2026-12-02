// MuiCropToolbar — Maple UI design-system Crop Toolbar organism
// (unified-component-catalog.md §4.5, contract crop-toolbar.md). The host
// owns the selected preset and decides what Reset and Done mean; the toolbar
// reports a preset choice, the straighten edit's start and end, Reset and
// Done.

import { ChangeDetectionStrategy, Component, computed, input, model, output } from '@angular/core';
import { MuiDragBarComponent } from '../drag-bar/mui-drag-bar.component';
import { MuiIconComponent } from '../icon/mui-icon.component';

export interface MuiCropPreset {
  readonly id: string;
  readonly label: string;
  readonly disabled?: boolean;
}

const CHIP_BASE =
  'chip flex-none rounded-sm border-[0.5px] px-3 py-1.5 font-sans text-[12px] leading-none whitespace-nowrap enabled:cursor-pointer disabled:cursor-not-allowed disabled:opacity-45 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary';
const CHIP_SELECTED = `${CHIP_BASE} is-selected border-primary bg-[color-mix(in_srgb,var(--color-primary)_15%,transparent)] font-semibold text-primary`;
const CHIP_RESTING = `${CHIP_BASE} border-border bg-surface-alt font-normal text-text-main enabled:hover:bg-surface-hover`;

function cropAngleLabel(angle: number): string {
  return `${angle.toFixed(1)}°`;
}

@Component({
  selector: 'mui-crop-toolbar',
  standalone: true,
  imports: [MuiDragBarComponent, MuiIconComponent],
  templateUrl: './mui-crop-toolbar.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: 'block' },
})
export class MuiCropToolbarComponent {
  readonly presets = input.required<readonly MuiCropPreset[]>();
  readonly selectedPresetId = input.required<string>();
  readonly angle = model<number>(0);
  readonly angleMin = input<number>(-45);
  readonly angleMax = input<number>(45);
  readonly canReset = input.required<boolean>();
  readonly idPrefix = input<string>('crop');

  readonly presetSelected = output<string>();
  readonly straightenStarted = output<void>();
  readonly straightenEnded = output<void>();
  readonly resetRequested = output<void>();
  readonly doneRequested = output<void>();

  protected readonly angleLabel = computed(() => cropAngleLabel(this.angle()));

  protected chipClass(preset: MuiCropPreset): string {
    return preset.id === this.selectedPresetId() ? CHIP_SELECTED : CHIP_RESTING;
  }
}
