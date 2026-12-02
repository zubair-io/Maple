import { ChangeDetectionStrategy, Component } from '@angular/core';
import { MuiCropToolbarComponent } from '@maple-ui';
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
  cropToolbarAspect = '4:5';
  cropToolbarAngle = 2.5;
  cropToolbarLastEvent = '—';

  onCropToolbarReset(): void {
    this.cropToolbarLastEvent = 'reset';
  }
  wizardIndex = 0;
  wizardLibraryPath = '';

  get wizardCanGoNext(): boolean {
    return this.wizardIndex !== 0 || this.wizardLibraryPath.trim().length > 0;
  }
}
