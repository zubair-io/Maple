import { ChangeDetectionStrategy, Component } from '@angular/core';
import { MuiPresetsPanelComponent, MuiScopesPanelComponent, MuiToolDockComponent } from '@maple-ui';
import type { MuiPresetItem, MuiScopeSample, MuiToolDockEntry } from '@maple-ui';
import { scopeSample } from './specimen-data';

// Organism specimens (collections, navigation, inspectors) — every card
// renders the real `mui-*` organism, composed from the wave 1-5 atoms,
// molecules, and templates, instead of the static Canvas.dc.html mockup
// markup this tier shipped with (same "no drift from the shipped
// implementation" rationale as tier-molecules2). Specimens are backed by
// local component state so selection, drag, expand/collapse, and panel
// edits are all real. Sample data is entirely fabricated: generated SVG
// thumbnails (never an external URL or real file path) and single-letter
// initials for people (never a real person's name), mirroring the
// convention already established by TierMolecules2Component.facesPeople.
@Component({
  selector: 'app-tier-organisms-collections',
  imports: [MuiPresetsPanelComponent, MuiScopesPanelComponent, MuiToolDockComponent],
  templateUrl: './tier-organisms-collections.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TierOrganismsCollectionsComponent {
  // --- Tool Dock ---
  readonly toolDockEntries: readonly MuiToolDockEntry[] = [
    { id: 'adjust', icon: 'gear', label: 'Adjust' },
    { id: 'color', icon: 'droplet', label: 'Color' },
    { divider: true },
    { id: 'crop', icon: 'split', label: 'Crop' },
    { id: 'retouch', icon: 'edit', label: 'Retouch' },
  ];
  toolDockActiveId: string | null = 'adjust';

  // --- Presets Panel ---
  private readonly presetsBase = new Date('2026-03-01T10:00:00Z').getTime();
  readonly presets: readonly MuiPresetItem[] = [
    { id: 'p1', name: 'Moody', updatedAt: this.presetsBase },
    { id: 'p2', name: 'Bright & Airy', updatedAt: this.presetsBase - 3 * 86_400_000 },
    { id: 'p3', name: 'Film Noir', updatedAt: this.presetsBase - 9 * 86_400_000 },
  ];

  // --- Scopes Panel ---
  readonly scopesSample: MuiScopeSample = scopeSample();
}
