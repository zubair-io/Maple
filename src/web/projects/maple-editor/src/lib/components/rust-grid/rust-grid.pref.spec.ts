import { afterEach, describe, expect, it } from 'vitest';
import { STORAGE_KEYS, TypedStorage } from '@maple-ui/util';
import { rememberRustGridChoice, rustGridEnabled } from './rust-grid.pref';

describe('Rust grid setting', () => {
  afterEach(() => TypedStorage.remove(STORAGE_KEYS.RUST_GRID));

  it('is off until turned on', () => {
    rememberRustGridChoice('');
    expect(rustGridEnabled()).toBe(false);
  });

  it('turns on from the opening address and stays on', () => {
    rememberRustGridChoice('?rustGrid=1');
    rememberRustGridChoice('');
    expect(rustGridEnabled()).toBe(true);
  });

  it('turns off from the opening address', () => {
    rememberRustGridChoice('?rustGrid=1');
    rememberRustGridChoice('?rustGrid=0');
    expect(rustGridEnabled()).toBe(false);
  });

  it('ignores other values', () => {
    rememberRustGridChoice('?rustGrid=yes');
    expect(rustGridEnabled()).toBe(false);
  });
});
