import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import { MuiPresetsPanelComponent, type MuiPresetItem } from './mui-presets-panel.component';

const BUILT_IN: readonly MuiPresetItem[] = [
  { id: 'flat', name: 'Flat', summary: '2 settings' },
  { id: 'punchy', name: 'Punchy', summary: '4 settings' },
];
const SAVED: readonly MuiPresetItem[] = [
  { id: 'p1', name: 'Moody', summary: '5 settings' },
  { id: 'p2', name: 'Bright & Airy', summary: '1 setting' },
];

function render(inputs: Record<string, unknown> = {}): {
  fixture: ComponentFixture<MuiPresetsPanelComponent>;
  events: string[];
  byTestId: (id: string) => HTMLElement | null;
} {
  TestBed.configureTestingModule({ imports: [MuiPresetsPanelComponent] });
  const fixture = TestBed.createComponent(MuiPresetsPanelComponent);
  const all = {
    builtIn: BUILT_IN,
    saved: SAVED,
    canSave: false,
    saveHint: 'Saves 3 edited settings.',
    ...inputs,
  };
  for (const [name, value] of Object.entries(all)) fixture.componentRef.setInput(name, value);
  const events: string[] = [];
  const panel = fixture.componentInstance;
  panel.saveRequested.subscribe(() => events.push('save'));
  panel.applied.subscribe((id) => events.push(`apply ${id}`));
  panel.deleted.subscribe((id) => events.push(`delete ${id}`));
  fixture.detectChanges();
  const byTestId = (id: string): HTMLElement | null =>
    fixture.nativeElement.querySelector(`[data-testid="${id}"]`);
  return { fixture, events, byTestId };
}

describe('MuiPresetsPanelComponent', () => {
  it('shows a title, the hint and a Built-in and a Saved section', () => {
    const { fixture, byTestId } = render();
    const text: string = fixture.nativeElement.textContent;
    expect(text).toContain('Presets');
    expect(byTestId('preset-save-hint')!.textContent).toContain('Saves 3 edited settings.');
    const sections = [...fixture.nativeElement.querySelectorAll('.section')].map((el) =>
      (el as HTMLElement).textContent!.trim(),
    );
    expect(sections).toEqual(['Built-in', 'Saved']);
    expect(byTestId('preset-apply-flat')!.textContent).toContain('Flat');
    expect(byTestId('preset-apply-flat')!.textContent).toContain('2 settings');
    expect(byTestId('preset-apply-p1')!.textContent).toContain('Moody');
  });

  it('carries the host identifier', () => {
    const { byTestId } = render({ testId: 'editor-presets-panel' });
    expect(byTestId('editor-presets-panel')).not.toBeNull();
  });

  it('keeps Save disabled and muted until the host says a save is possible', () => {
    const { fixture, byTestId, events } = render();
    const save = byTestId('preset-save') as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    expect(save.classList.contains('text-text-muted')).toBe(true);
    save.click();
    expect(events).toEqual([]);

    fixture.componentRef.setInput('canSave', true);
    fixture.detectChanges();
    expect(save.disabled).toBe(false);
    expect(save.classList.contains('text-primary')).toBe(true);
    save.click();
    expect(events).toEqual(['save']);
  });

  it('gives the draft name to the host and saves on Return only when possible', () => {
    const { fixture, byTestId, events } = render();
    const field = byTestId('preset-name-input') as HTMLInputElement;
    expect(field.getAttribute('aria-label')).toBe('New preset name');
    field.value = 'Evening';
    field.dispatchEvent(new Event('input'));
    expect(fixture.componentInstance.draftName()).toBe('Evening');

    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    expect(events).toEqual([]);
    fixture.componentRef.setInput('canSave', true);
    fixture.detectChanges();
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    expect(events).toEqual(['save']);
  });

  it('shows the draft name the host sets', () => {
    const { fixture, byTestId } = render({ draftName: 'Evening' });
    expect((byTestId('preset-name-input') as HTMLInputElement).value).toBe('Evening');
    fixture.componentRef.setInput('draftName', '');
    fixture.detectChanges();
    expect((byTestId('preset-name-input') as HTMLInputElement).value).toBe('');
  });

  it('shows the host error under the hint', () => {
    const { fixture, byTestId } = render();
    expect(byTestId('presets-error')).toBeNull();
    fixture.componentRef.setInput('errorText', 'Could not save the preset.');
    fixture.detectChanges();
    expect(byTestId('presets-error')!.textContent).toContain('Could not save the preset.');
    expect(byTestId('presets-error')!.getAttribute('role')).toBe('alert');
  });

  it('shows Loading in the Saved section while loading, with the built-ins still listed', () => {
    const { byTestId } = render({ loading: true });
    expect(byTestId('presets-loading')!.textContent).toContain('Loading…');
    expect(byTestId('preset-apply-p1')).toBeNull();
    expect(byTestId('preset-apply-flat')).not.toBeNull();
  });

  it('asks for a name when nothing is saved', () => {
    const { byTestId } = render({ saved: [] });
    expect(byTestId('presets-empty')!.textContent).toContain('Nothing saved yet');
    expect(byTestId('presets-loading')).toBeNull();
  });

  it('applies a built-in or a saved preset on a press of its row', () => {
    const { byTestId, events } = render();
    byTestId('preset-apply-flat')!.click();
    byTestId('preset-apply-p2')!.click();
    expect(events).toEqual(['apply flat', 'apply p2']);
    expect(byTestId('preset-apply-p2')!.getAttribute('aria-label')).toBe(
      'Apply preset Bright & Airy',
    );
  });

  it('offers a delete on saved presets only', () => {
    const { byTestId } = render();
    expect(byTestId('preset-delete-flat')).toBeNull();
    expect(byTestId('preset-delete-p1')!.getAttribute('aria-label')).toBe('Delete preset Moody');
  });

  it('turns the row into an inline confirm, and reports the delete only on confirm', () => {
    const { fixture, byTestId, events } = render();
    byTestId('preset-delete-p1')!.click();
    fixture.detectChanges();
    expect(events).toEqual([]);
    expect(byTestId('preset-apply-p1')).toBeNull();
    expect(fixture.nativeElement.textContent).toContain('Delete “Moody”?');
    expect(byTestId('preset-delete-confirm-p1')!.getAttribute('aria-label')).toBe(
      'Confirm delete Moody',
    );
    expect(byTestId('preset-delete-cancel-p1')!.getAttribute('aria-label')).toBe('Cancel delete');
    expect(byTestId('preset-apply-p2')).not.toBeNull();

    byTestId('preset-delete-confirm-p1')!.click();
    fixture.detectChanges();
    expect(events).toEqual(['delete p1']);
    expect(byTestId('preset-delete-confirm-p1')).toBeNull();
  });

  it('restores the row when the delete is cancelled', () => {
    const { fixture, byTestId, events } = render();
    byTestId('preset-delete-p1')!.click();
    fixture.detectChanges();
    byTestId('preset-delete-cancel-p1')!.click();
    fixture.detectChanges();
    expect(events).toEqual([]);
    expect(byTestId('preset-apply-p1')).not.toBeNull();
  });

  it('opens no dialog', () => {
    const { fixture, byTestId } = render();
    byTestId('preset-delete-p1')!.click();
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('mui-dialog')).toBeNull();
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});
