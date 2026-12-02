import { ChangeDetectionStrategy, Component, computed, signal } from '@angular/core';
import { MuiPresetsPanelComponent, MuiScopesPanelComponent, MuiToolDockComponent } from '@maple-ui';
import type { MapleIconName, MuiPresetItem, MuiScopeSample, MuiToolDockEntry } from '@maple-ui';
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
  private readonly toolDockSelectedId = signal('adjust');
  readonly toolDockEntries = computed<readonly MuiToolDockEntry[]>(() => {
    const selectedId = this.toolDockSelectedId();
    const item = (id: string, icon: MapleIconName, label: string): MuiToolDockEntry => ({
      id,
      icon,
      label,
      selected: id === selectedId,
      modified: id === 'color',
      testId: `gallery-dock-${id}`,
    });
    return [
      item('adjust', 'gear', 'Adjust'),
      item('color', 'droplet', 'Color'),
      { divider: true },
      item('crop', 'tool-crop', 'Crop'),
      item('retouch', 'edit', 'Retouch'),
    ];
  });

  selectDockTool(id: string): void {
    this.toolDockSelectedId.set(id);
  }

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
