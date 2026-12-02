import { ChangeDetectionStrategy, Component, signal } from '@angular/core';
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
  readonly builtInPresets: readonly MuiPresetItem[] = [
    { id: 'flat', name: 'Flat', summary: '2 settings' },
    { id: 'punchy', name: 'Punchy', summary: '4 settings' },
  ];
  readonly savedPresets = signal<readonly MuiPresetItem[]>([
    { id: 'p1', name: 'Moody', summary: '5 settings' },
    { id: 'p2', name: 'Bright & Airy', summary: '3 settings' },
  ]);
  readonly presetDraftName = signal('');

  savePreset(): void {
    const name = this.presetDraftName().trim();
    this.savedPresets.update((list) => [
      ...list,
      { id: `saved-${list.length + 1}-${name}`, name, summary: '3 settings' },
    ]);
    this.presetDraftName.set('');
  }

  deletePreset(id: string): void {
    this.savedPresets.update((list) => list.filter((preset) => preset.id !== id));
  }

  // --- Scopes Panel ---
  readonly scopesSample: MuiScopeSample = scopeSample();
}
