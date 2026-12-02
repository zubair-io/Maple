import { ChangeDetectionStrategy, Component } from '@angular/core';
import {
  MuiButtonComponent,
  MuiExportModalComponent,
  MuiSelectivePasteModalComponent,
} from '@maple-ui';
import type {
  MuiExportResultBanner,
  MuiExportSettings,
  MuiSegmentedToggleOption,
  MuiSelectivePasteGroup,
} from '@maple-ui';
import { specimenLandscape, specimenPhoto } from './specimen-data';

// Organism specimens (modals) — Wave W6 Lane B, catalog section 4.4. Every
// card renders the real `mui-*` organism, composed from Wave 1–5
// atoms/molecules/templates, instead of the static Canvas.dc.html mockup
// markup this tier shipped with — same "no drift from the shipped
// implementation" rationale as tier-molecules1-form/tier-molecules2.
// Specimens are backed by local component state so opens/closes, drags,
// and confirmations are all real. Sections 4.5-4.8 (editing surfaces, map,
// communication, configuration) live in TierOrganismsEditingComponent —
// split out to stay under the file-budget ceiling.
@Component({
  selector: 'app-tier-organisms-modals',
  imports: [MuiButtonComponent, MuiExportModalComponent, MuiSelectivePasteModalComponent],
  templateUrl: './tier-organisms-modals.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TierOrganismsModalsComponent {
  readonly specimenPhoto = specimenPhoto;
  readonly specimenLandscape = specimenLandscape;

  // === 4.4 Modals ===

  // --- Export ---
  exportOpen = false;
  readonly exportFormatOptions: readonly MuiSegmentedToggleOption[] = [
    { value: 'jpeg', label: 'JPEG' },
    { value: 'tiff', label: 'TIFF' },
    { value: 'dng', label: 'DNG' },
  ];
  readonly exportColorSpaceOptions: readonly MuiSegmentedToggleOption[] = [
    { value: 'srgb', label: 'sRGB' },
    { value: 'p3', label: 'Display P3' },
    { value: 'rec2020', label: 'Rec.2020' },
  ];
  exportFormat = 'jpeg';
  exportQuality = 90;
  exportColorSpace = 'srgb';
  exportExporting = false;
  exportProgress = 70;
  exportResultBanner: MuiExportResultBanner | null = null;
  exportLastEvent = '—';

  onExportRequested(settings: MuiExportSettings): void {
    this.exportExporting = true;
    this.exportResultBanner = null;
    this.exportLastEvent = `export → ${settings.format} / ${settings.colorSpace} @ q${settings.quality}`;
  }

  // --- Selective Paste ---
  selectivePasteOpen = false;
  selectivePasteGroups: readonly MuiSelectivePasteGroup[] = [
    {
      id: 'exposure',
      label: 'Exposure',
      description: 'Exposure, contrast, tone curve',
      enabled: true,
    },
    {
      id: 'color',
      label: 'Color',
      description: 'White balance, HSL, color grading',
      enabled: true,
    },
    { id: 'crop', label: 'Crop', description: 'Crop rect and straighten angle', enabled: false },
  ];
  selectivePasteLastEvent = '—';

  onPasteConfirmed(ids: readonly string[]): void {
    this.selectivePasteLastEvent = `pasted → ${ids.join(', ') || 'none'}`;
  }
}
