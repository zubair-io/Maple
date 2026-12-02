import { describe, expect, it } from 'vitest';

import {
  clampToRange,
  formatScrubValue,
  isScrubModified,
  scrubFeedback,
  scrubKeyboardStep,
} from './scrub-math';

describe('scrub math', () => {
  it('takes the keyboard step from the width of the range', () => {
    expect(scrubKeyboardStep(-4, 4)).toBe(0.01);
    expect(scrubKeyboardStep(0, 10)).toBe(0.01);
    expect(scrubKeyboardStep(-100, 100)).toBe(1);
    expect(scrubKeyboardStep(0, 4999)).toBe(1);
    expect(scrubKeyboardStep(2000, 7000)).toBe(50);
    expect(scrubKeyboardStep(2000, 12000)).toBe(50);
  });

  it('calls a value modified only when it really differs from the default', () => {
    expect(isScrubModified(0, 0, -100, 100)).toBe(false);
    expect(isScrubModified(1e-9, 0, -100, 100)).toBe(false);
    expect(isScrubModified(0.5, 0, -100, 100)).toBe(true);
    expect(isScrubModified(6500, 6500, 2000, 12000)).toBe(false);
    expect(isScrubModified(6550, 6500, 2000, 12000)).toBe(true);
  });

  it('reports a limit on arriving at an end and a notch on crossing the default', () => {
    expect(scrubFeedback(10, 10, -100, 100, 0)).toBeNull();
    expect(scrubFeedback(90, 100, -100, 100, 0)).toBe('limit');
    expect(scrubFeedback(-90, -100, -100, 100, 0)).toBe('limit');
    expect(scrubFeedback(-5, 5, -100, 100, 0)).toBe('notch');
    expect(scrubFeedback(5, 0, -100, 100, 0)).toBe('notch');
    expect(scrubFeedback(5, 10, -100, 100, 0)).toBeNull();
    expect(scrubFeedback(6400, 6600, 2000, 12000, 6500)).toBe('notch');
    expect(scrubFeedback(30, 20, 0, 100, 25)).toBe('notch');
  });

  it('prefers the limit when one move both crosses the default and reaches an end', () => {
    expect(scrubFeedback(-5, 100, -100, 100, 0)).toBe('limit');
  });

  it('formats whole numbers for a wide range and two decimals for a narrow one', () => {
    expect(formatScrubValue(42.4, -100, 100)).toBe('+42');
    expect(formatScrubValue(-42.6, -100, 100)).toBe('-43');
    expect(formatScrubValue(1.234, -4, 4)).toBe('+1.23');
    expect(formatScrubValue(-0.5, -4, 4)).toBe('-0.50');
    expect(formatScrubValue(6500, 2000, 12000)).toBe('+6500');
  });

  it('shows a plain 0 for a value that would round to zero', () => {
    expect(formatScrubValue(0, -100, 100)).toBe('0');
    expect(formatScrubValue(0.5, -100, 100)).toBe('0');
    expect(formatScrubValue(-0.4, -100, 100)).toBe('0');
    expect(formatScrubValue(0.004, -4, 4)).toBe('0');
    expect(formatScrubValue(0.005, -4, 4)).toBe('+0.01');
  });

  it('clamps to the range', () => {
    expect(clampToRange(5, 0, 1)).toBe(1);
    expect(clampToRange(-5, 0, 1)).toBe(0);
    expect(clampToRange(0.3, 0, 1)).toBe(0.3);
  });
});
