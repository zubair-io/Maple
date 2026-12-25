import {
  type AdjustmentModel,
  defaultAdjustmentModel,
  isIdentityCrop,
} from '../models/adjustment-model';

/**
 * Every develop setting at its default, white balance at As Shot, and the crop
 * left alone. An older crop keeps the framing it was placed on (#6836).
 */
export function resetPatch(
  current: AdjustmentModel,
  asShot: { temperature: number; tint: number } | undefined,
): Partial<AdjustmentModel> {
  const { crop: _kept, ...defaults } = defaultAdjustmentModel();
  return {
    ...defaults,
    lensFrameLegacy: current.lensFrameLegacy && !isIdentityCrop(current.crop),
    temperature: asShot?.temperature ?? defaults.temperature,
    tint: asShot?.tint ?? defaults.tint,
    whiteBalancePreset: 'As Shot',
    profile: 'Auto',
  };
}
