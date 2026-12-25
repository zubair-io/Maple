import { type AdjustmentModel, defaultAdjustmentModel } from '../models/adjustment-model';

/**
 * Every develop setting at its default, white balance at As Shot, and the crop
 * left alone. The older framing stays too: besides the crop, the sidecar can hold
 * masks and removals placed on it that this model doesn't list (#6836).
 */
export function resetPatch(
  current: AdjustmentModel,
  asShot: { temperature: number; tint: number } | undefined,
): Partial<AdjustmentModel> {
  const { crop: _kept, ...defaults } = defaultAdjustmentModel();
  return {
    ...defaults,
    lensFrameLegacy: current.lensFrameLegacy,
    temperature: asShot?.temperature ?? defaults.temperature,
    tint: asShot?.tint ?? defaults.tint,
    whiteBalancePreset: 'As Shot',
    profile: 'Auto',
  };
}
