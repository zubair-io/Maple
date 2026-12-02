import { ChangeDetectionStrategy, Component, signal } from '@angular/core';
import {
  MuiBannerComponent,
  MuiChipRowComponent,
  MuiDragBarComponent,
  MuiEmptyStateComponent,
  MuiFormFieldComponent,
  MuiFrameTimeHudComponent,
  MuiInlineRenameFieldComponent,
  MuiListRowComponent,
  MuiLivingSliderComponent,
  MuiPad2dComponent,
  MuiRatingFlagsComponent,
  MuiSearchBarComponent,
  MuiSliderComponent,
  MuiTabsComponent,
  MuiToastContainerComponent,
  MuiTreeRowComponent,
  MuiValueChipComponent,
  MuiValueHudComponent,
} from '@maple-ui';
import type { MuiChip, MuiPad2dValue, MuiTab, MuiToastEntry } from '@maple-ui';

// Molecules L1 (form, selection, feedback) specimens — Wave 3 Lane A
// (#3000). Every card renders the real `mui-*` molecule, composed from the
// wave 1/2 atoms, instead of the static Canvas.dc.html mockup markup this
// tier shipped with — so this page can never drift from the shipped
// implementation. Specimens are backed by local component state so drags,
// clicks, and keyboard operation are all real, not decorative.
function extensionOf(name: string): string {
  const dot = name.lastIndexOf('.');
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : '';
}

@Component({
  selector: 'app-tier-molecules1-form',
  imports: [
    MuiBannerComponent,
    MuiChipRowComponent,
    MuiDragBarComponent,
    MuiEmptyStateComponent,
    MuiFormFieldComponent,
    MuiFrameTimeHudComponent,
    MuiInlineRenameFieldComponent,
    MuiListRowComponent,
    MuiLivingSliderComponent,
    MuiPad2dComponent,
    MuiRatingFlagsComponent,
    MuiSearchBarComponent,
    MuiSliderComponent,
    MuiTabsComponent,
    MuiToastContainerComponent,
    MuiTreeRowComponent,
    MuiValueChipComponent,
    MuiValueHudComponent,
  ],
  templateUrl: './tier-molecules1-form.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TierMolecules1FormComponent {
  // --- 2.1 Form & entry ---
  filenameValue = 'test_0003.NEF';
  filenameError: string | null = null;
  readonly renameValue = signal('test_0003.dng');
  readonly changesExtension = (original: string, proposed: string): boolean =>
    extensionOf(original) !== extensionOf(proposed);
  searchValue = '';
  sliderValue = 0.3;
  warpValue = 40;
  warmthValue = 0.6;
  readonly warmthGradient = 'linear-gradient(90deg, #3b82f6, #f5f2eb, #f59e0b)';
  straightenValue = 8;
  rulerWarmthValue = -30;
  padValue: MuiPad2dValue = { x: 0.35, y: -0.2 };

  // --- 2.2 Selection ---
  readonly filterChips: readonly MuiChip[] = [
    { id: 'all', label: 'All' },
    { id: 'photos', label: 'Photos' },
    { id: 'videos', label: 'Videos' },
  ];
  filterSelected: string | null = 'all';
  readonly toolTabs: readonly MuiTab[] = [
    { id: 'light', label: 'Light' },
    { id: 'color', label: 'Color' },
    { id: 'detail', label: 'Detail' },
  ];
  activeTab = 'light';
  notebooksExpanded = true;
  ratingValue = 3;
  ratingFlag: 'none' | 'pick' | 'reject' = 'reject';
  // Fixed reference instant — a live `Date.now()` in the template would make
  // this specimen silently drift as the page stays open (same rationale as
  // TierAtomsComponent's timestamp fixtures).
  readonly meetingNotesTimestamp = Date.now() - 2 * 60_000;

  // --- 2.3 Feedback & messaging ---
  readonly toastEntries: readonly MuiToastEntry[] = [
    { id: 'saved', variant: 'success', message: 'Saved', autoDismissMs: null },
    { id: 'syncing', variant: 'info', message: 'Syncing…', autoDismissMs: null },
  ];
}
