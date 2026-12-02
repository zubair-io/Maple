import { ChangeDetectionStrategy, Component, computed, signal } from '@angular/core';
import { MuiCropToolbarComponent } from '@maple-ui';
import type { MuiCropPreset } from '@maple-ui';
import { specimenLandscape, specimenPhoto } from './specimen-data';

// Organism specimens (editing surfaces, map, communication, configuration)
// — Wave W6 Lane B, catalog sections 4.5-4.8. Every card renders the real
// `mui-*` organism, composed from Wave 1–5 atoms/molecules/templates,
// instead of the static Canvas.dc.html mockup markup this tier shipped
// with — same "no drift from the shipped implementation" rationale as
// tier-molecules1-form/tier-molecules2. Specimens are backed by local
// component state so opens/closes, drags, and confirmations are all real.
// Section 4.4 (modals) lives in TierOrganismsModalsComponent — split out
// to stay under the file-budget ceiling.
@Component({
  selector: 'app-tier-organisms-editing',
  imports: [MuiCropToolbarComponent],
  templateUrl: './tier-organisms-editing.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TierOrganismsEditingComponent {
  readonly specimenPhoto = specimenPhoto;
  readonly specimenLandscape = specimenLandscape;

  // --- Crop Toolbar ---
  readonly cropPresets: readonly MuiCropPreset[] = [
    'Free',
    'Original',
    '1:1',
    '4:5',
    '3:2',
    '16:9',
  ].map((label) => ({ id: label.toLowerCase(), label }));
  readonly cropPresetId = signal('4:5');
  readonly cropAngle = signal(2.5);
  readonly cropLastEvent = signal('—');
  readonly cropCanReset = computed(() => this.cropAngle() !== 0 || this.cropPresetId() !== 'free');

  selectCropPreset(id: string): void {
    this.cropPresetId.set(id);
    this.cropLastEvent.set(`preset ${id}`);
  }

  resetCrop(): void {
    this.cropPresetId.set('free');
    this.cropAngle.set(0);
    this.cropLastEvent.set('reset');
  }
  wizardIndex = 0;
  wizardLibraryPath = '';

  get wizardCanGoNext(): boolean {
    return this.wizardIndex !== 0 || this.wizardLibraryPath.trim().length > 0;
  }
}
