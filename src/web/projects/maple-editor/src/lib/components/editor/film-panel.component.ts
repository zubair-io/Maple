// Film picker and strength slider. Featured and legacy looks use the same XMP field.

import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from '@angular/core';
import { LibraryStateService } from '../../state/library-state.service';
import { EditorStateService } from '../../editor/editor-state.service';
import { MuiLivingSliderComponent, MuiToggleComponent } from '@maple-ui';
import { BrowsePreferencesService } from '../../state/browse-preferences.service';
import {
  FEATURED_FILM_LOOK_IDS,
  FILM_SIMULATION_IDS,
  FILM_CATALOG,
  type FilmCategory,
} from '../../generated/film-catalog.generated';
import { isSupportedRaw } from '../../state/raw-extensions';
import {
  ADJUSTMENT_RANGES,
  defaultAdjustmentModel,
  type AdjustmentModel,
} from '../../models/adjustment-model';

/** Display order + label for each of the catalog's 6 categories. */
const CATEGORY_ORDER: readonly FilmCategory[] = [
  'color_negative',
  'slide',
  'black_white',
  'cinema_print',
  'consumer_vintage',
  'instant',
];

const CATEGORY_LABEL: Record<FilmCategory, string> = {
  color_negative: 'Color Negative',
  slide: 'Slide',
  black_white: 'Black & White',
  cinema_print: 'Cinema Print',
  consumer_vintage: 'Consumer / Vintage',
  instant: 'Instant',
};

/** One category's row group, pre-filtered from `FILM_CATALOG`. */
interface FilmCategoryGroup {
  readonly category: FilmCategory;
  readonly label: string;
  readonly looks: ReadonlyArray<(typeof FILM_CATALOG)[number]>;
}

/** Grouped once at module scope — `FILM_CATALOG` is static generated data,
 *  so this never needs to recompute per component instance. */
const CATEGORY_GROUPS: readonly FilmCategoryGroup[] = CATEGORY_ORDER.map((category) => ({
  category,
  label: CATEGORY_LABEL[category],
  looks: FILM_CATALOG.filter((entry) => entry.category === category),
}));

const FEATURED_LOOKS = FEATURED_FILM_LOOK_IDS.flatMap((id) =>
  FILM_CATALOG.filter((entry) => entry.id === id),
);

const SIMULATIONS = FEATURED_LOOKS.map((entry, i) => ({ ...entry, id: FILM_SIMULATION_IDS[i] }));
const GRAIN_DEFAULT = defaultAdjustmentModel().filmGrain;

/** The category chip row's options, in `CATEGORY_ORDER` declaration order —
 *  the six chips always present in the same order, mirroring
 *  `FilmCategory.allCases` on the Apple side. */
interface FilmCategoryOption {
  readonly id: FilmCategory;
  readonly label: string;
}
const CATEGORY_OPTIONS: readonly FilmCategoryOption[] = CATEGORY_ORDER.map((id) => ({
  id,
  label: CATEGORY_LABEL[id],
}));

const STRENGTH_RANGE = ADJUSTMENT_RANGES.filmStrength;

@Component({
  selector: 'film-panel',
  standalone: true,
  imports: [MuiLivingSliderComponent, MuiToggleComponent],
  templateUrl: './film-panel.component.html',
  host: { class: 'block min-h-0' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FilmPanelComponent {
  private readonly library = inject(LibraryStateService);
  private readonly editorState = inject(EditorStateService);

  readonly categories = CATEGORY_OPTIONS;
  readonly preferences = inject(BrowsePreferencesService);
  private readonly legacySelected = signal(false);
  readonly showsLegacy = computed(() => this.preferences.showLegacyFilm() && this.legacySelected());
  readonly hiddenSelection = computed(() => {
    const id = this.activeLookId();
    if (
      this.preferences.showLegacyFilm() ||
      (!this.supportsSimulation() && FEATURED_FILM_LOOK_IDS.includes(id))
    )
      return null;
    return FILM_CATALOG.find((entry) => entry.id === id)?.name;
  });

  selectLegacy(selected: boolean): void {
    this.legacySelected.set(selected);
  }

  readonly supportsSimulation = computed(() =>
    isSupportedRaw(this.library.focusedAsset()?.filename ?? ''),
  );
  readonly isSimulation = computed(() => FILM_SIMULATION_IDS.includes(this.activeLookId()));
  readonly grain = computed(() => this.adj()?.filmGrain ?? GRAIN_DEFAULT);
  readonly grainRange = ADJUSTMENT_RANGES.filmGrain;
  readonly strengthMin = STRENGTH_RANGE[0];
  readonly strengthMax = STRENGTH_RANGE[1];

  private readonly adj = computed<AdjustmentModel | null>(() => {
    const id = this.library.focusedAssetId();
    return id ? this.library.adjustmentFor(id)() : null;
  });

  /** '' (the model default) when no look is selected — drives the "None"
   *  row's active state and gates the strength slider. */
  readonly activeLookId = computed<string>(() => this.adj()?.filmLook ?? '');

  readonly hasActiveLook = computed<boolean>(() => this.activeLookId().length > 0);

  readonly strength = computed<number>(() => this.adj()?.filmStrength ?? this.strengthMax);

  readonly grainDefault = GRAIN_DEFAULT;

  /** The category chip row's current selection — re-derived (see the
   *  constructor effect) rather than remembered indefinitely, so it always
   *  reflects the active look whenever Film is (re-)armed. */
  readonly selectedCategory = signal<FilmCategory>(CATEGORY_ORDER[0]);

  /** Only the SELECTED category's looks — the None row (rendered separately
   *  in the template) stays pinned above them regardless of category. */
  readonly activeGroup = computed<FilmCategoryGroup>(() => {
    const category = this.selectedCategory();
    return CATEGORY_GROUPS.find((group) => group.category === category) ?? CATEGORY_GROUPS[0];
  });

  readonly visibleLooks = computed(() =>
    this.showsLegacy()
      ? this.activeGroup().looks.filter(
          (entry) => this.supportsSimulation() || !FEATURED_FILM_LOOK_IDS.includes(entry.id),
        )
      : this.supportsSimulation()
        ? SIMULATIONS
        : FEATURED_LOOKS,
  );

  constructor() {
    // Restore the active look's location when opening Film or changing photos.
    effect(() => {
      const tool = this.editorState.armedTool();
      this.library.focusedAssetId(); // tracked for its identity only — the
      // value itself is re-read (untracked, via activeLookId) below.
      if (tool !== 'filmLook') return;
      const lookId = untracked(this.activeLookId);
      const entry = FILM_CATALOG.find((item) => item.id === lookId);
      this.legacySelected.set(
        !!entry && (this.supportsSimulation() || !FEATURED_FILM_LOOK_IDS.includes(lookId)),
      );
      this.selectedCategory.set(entry?.category ?? CATEGORY_ORDER[0]);
    });
  }

  isActive(lookId: string): boolean {
    return this.activeLookId() === lookId;
  }

  isCategoryActive(category: FilmCategory): boolean {
    return this.selectedCategory() === category;
  }

  /** Mutually-exclusive color/border/weight quadruple for a category
   * chip's active state (Tailwind port #3071) — same shape as
   * `ControlCardComponent.subtoolChipClass`, rescoped here since Angular's
   * `styleUrl` encapsulation can't share the class across components. */
  protected filmCategoryChipClass(active: boolean): string {
    const base =
      'film-category-chip shrink-0 cursor-pointer rounded-[20px] border-[0.5px] px-[11px] py-[3px] text-[11px] whitespace-nowrap transition-[background,border-color] duration-[120ms] ease-out focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[color:var(--pro-accent)]';
    return active
      ? `${base} film-category-chip--active border-[color:var(--pro-accent)] bg-[color:var(--pro-accent-28)] font-semibold text-[color:var(--pro-accent)]`
      : `${base} border-[color:var(--pro-border)] bg-transparent text-[color:var(--pro-text-muted)]`;
  }

  /** Mutually-exclusive color/background pair for a film-look row
   * (Tailwind port #3071) — `film-look-row` and `film-look-row--active`
   * kept bare (asserted via `querySelectorAll`/`classList.contains` in
   * film-panel.component.spec.ts). `isNone` adds the "None" row's always-
   * bold top-rounded-only treatment on top, independent of active state. */
  protected filmLookRowClass(active: boolean, isNone: boolean): string {
    const base =
      'film-look-row block w-full cursor-pointer rounded-md border-none px-2.5 py-[7px] text-left text-[13px]';
    const noneExtra = isNone
      ? ' film-look-row--none rounded-t-md rounded-b-none border-b border-border font-semibold'
      : '';
    const colorState = active
      ? ' film-look-row--active bg-[color-mix(in_srgb,var(--mpl-primary,#ea580c)_18%,transparent)] font-semibold text-[color:var(--mpl-primary,#ea580c)]'
      : ' text-[color:var(--mpl-text-main,#e8e6e3)] hover:bg-[color-mix(in_srgb,var(--mpl-text-main,#e8e6e3)_6%,transparent)]';
    return base + noneExtra + colorState;
  }

  selectCategory(category: FilmCategory): void {
    this.selectedCategory.set(category);
  }

  selectLook(lookId: string): void {
    const id = this.library.focusedAssetId();
    if (!id) return;
    this.library.updateAdjustment(id, { filmLook: lookId });
  }

  selectNone(): void {
    this.selectLook('');
  }

  onStrengthChange(value: number): void {
    const id = this.library.focusedAssetId();
    if (!id) return;
    this.library.updateAdjustment(id, { filmStrength: value });
  }

  onGrainChange(value = GRAIN_DEFAULT): void {
    const id = this.library.focusedAssetId();
    if (id && this.isSimulation())
      this.library.updateAdjustment(id, { filmGrain: Number(value.toFixed(2)) });
  }

  onStrengthReset(): void {
    this.onStrengthChange(this.strengthMax);
  }
}
