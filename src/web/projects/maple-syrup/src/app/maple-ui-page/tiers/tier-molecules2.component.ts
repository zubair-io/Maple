import { ChangeDetectionStrategy, Component } from '@angular/core';
import {
  MuiButtonComponent,
  MuiCardComponent,
  MuiDialogComponent,
  MuiKeywordRowComponent,
  MuiMediaCellComponent,
  MuiProgressStepComponent,
  MuiSettingsRowComponent,
  MuiTextComponent,
} from '@maple-ui';
import type { MuiChip } from '@maple-ui';

// Molecules L2 specimens (unified-component-catalog.md §3) — Wave 4
// (#3000). Every card renders the real `mui-*` molecule, composed from the
// wave 1-3 atoms and Level-1 molecules, instead of the static Canvas.dc.html
// mockup markup this tier shipped with — same "no drift from the shipped
// implementation" rationale as tier-molecules1-form. Specimens are backed by
// local component state so drags, clicks, and streaming are all real.
@Component({
  selector: 'app-tier-molecules2',
  imports: [
    MuiButtonComponent,
    MuiCardComponent,
    MuiDialogComponent,
    MuiKeywordRowComponent,
    MuiMediaCellComponent,
    MuiProgressStepComponent,
    MuiSettingsRowComponent,
    MuiTextComponent,
  ],
  templateUrl: './tier-molecules2.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TierMolecules2Component {
  // Small inline SVG data URI — no network dependency, same convention as
  // TierAtomsComponent.specimenPhoto.
  readonly specimenPhoto =
    "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='80' height='80'>" +
    "<rect width='80' height='80' fill='%23c4493a'/>" +
    "<circle cx='40' cy='32' r='14' fill='%23422016'/>" +
    "<rect x='16' y='52' width='48' height='20' rx='8' fill='%23422016'/></svg>";

  // --- Media Cell ---
  mediaCellFilename = 'DSC_0003.NEF';

  // --- Dialog ---
  dialogOpen = false;

  // --- Keyword Row ---
  readonly keywordChips: readonly MuiChip[] = [
    { id: 'family', label: 'family' },
    { id: '2026', label: '2026' },
  ];
}
