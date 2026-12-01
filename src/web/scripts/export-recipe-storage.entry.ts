import * as directory from './export-recipe-directory.entry';
/** Browser verification entry: bundles the production IndexedDB store unchanged. */
import * as store from '../projects/maple-editor/src/lib/export/export-recipe-store';
import { DEFAULT_EXPORT_RECIPE } from '../projects/maple-editor/src/lib/generated/export-recipe.generated';
Object.assign(globalThis, {
  recipeStorage: { ...store, ...directory, defaultRecipe: DEFAULT_EXPORT_RECIPE },
});
