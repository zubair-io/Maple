import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import {
  MuiInlineRenameFieldComponent,
  renameSubmission,
} from './mui-inline-rename-field.component';

const changesExtension = (original: string, proposed: string): boolean =>
  original.split('.').pop() !== proposed.split('.').pop();

function render(inputs: Record<string, unknown> = {}): {
  fixture: ComponentFixture<MuiInlineRenameFieldComponent>;
  field: HTMLInputElement;
  events: string[];
} {
  TestBed.configureTestingModule({ imports: [MuiInlineRenameFieldComponent] });
  const fixture = TestBed.createComponent(MuiInlineRenameFieldComponent);
  fixture.componentRef.setInput('filename', 'IMG_0001.dng');
  for (const [name, value] of Object.entries(inputs)) fixture.componentRef.setInput(name, value);
  const events: string[] = [];
  fixture.componentInstance.committed.subscribe((name) => events.push(`commit ${name}`));
  fixture.componentInstance.cancelled.subscribe(() => events.push('cancel'));
  document.body.appendChild(fixture.nativeElement);
  fixture.detectChanges();
  TestBed.tick();
  const field: HTMLInputElement = fixture.nativeElement.querySelector('input');
  return { fixture, field, events };
}

function type(field: HTMLInputElement, value: string): void {
  field.value = value;
  field.dispatchEvent(new Event('input'));
}

function press(field: HTMLInputElement, key: string): KeyboardEvent {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
  field.dispatchEvent(event);
  return event;
}

describe('renameSubmission', () => {
  it('ignores a blank name', () => {
    expect(renameSubmission('a.dng', '   ', changesExtension)).toEqual({ kind: 'ignore' });
  });

  it('cancels an unchanged name, ignoring surrounding space', () => {
    expect(renameSubmission('a.dng', ' a.dng ', changesExtension)).toEqual({ kind: 'cancel' });
  });

  it('asks before a name with a different extension', () => {
    expect(renameSubmission('a.dng', 'a.jpg', changesExtension)).toEqual({
      kind: 'confirmExtensionChange',
      name: 'a.jpg',
    });
  });

  it('commits any other name, trimmed', () => {
    expect(renameSubmission('a.dng', ' b.dng ', changesExtension)).toEqual({
      kind: 'commit',
      name: 'b.dng',
    });
  });

  it('never warns when the host gives no extension test', () => {
    expect(renameSubmission('a.dng', 'a.jpg', () => false)).toEqual({
      kind: 'commit',
      name: 'a.jpg',
    });
  });
});

describe('MuiInlineRenameFieldComponent', () => {
  it('is the field alone, seeded with the full name, focused and selected', () => {
    const { fixture, field } = render();
    expect(fixture.nativeElement.querySelector('button')).toBeNull();
    expect(field.value).toBe('IMG_0001.dng');
    expect(document.activeElement).toBe(field);
    expect(field.selectionStart).toBe(0);
    expect(field.selectionEnd).toBe('IMG_0001.dng'.length);
    expect(field.getAttribute('aria-label')).toBe('Filename');
  });

  it('leaves focus alone when the host turns autofocus off', () => {
    const { field } = render({ autofocus: false });
    expect(field.value).toBe('IMG_0001.dng');
    expect(document.activeElement).not.toBe(field);
  });

  it('commits a new name on Enter', () => {
    const { field, events } = render();
    type(field, 'sunrise.dng');
    const enter = press(field, 'Enter');
    expect(enter.defaultPrevented).toBe(true);
    expect(events).toEqual(['commit sunrise.dng']);
  });

  it('ignores a blank name and stays open', () => {
    const { field, events } = render();
    type(field, '   ');
    press(field, 'Enter');
    expect(events).toEqual([]);
  });

  it('cancels on Enter when the name is unchanged', () => {
    const { field, events } = render();
    press(field, 'Enter');
    expect(events).toEqual(['cancel']);
  });

  it('cancels on Escape', () => {
    const { field, events } = render();
    type(field, 'other.dng');
    const escape = press(field, 'Escape');
    expect(escape.defaultPrevented).toBe(true);
    expect(events).toEqual(['cancel']);
  });

  it('does not commit when the field loses focus', () => {
    const { field, events } = render();
    type(field, 'other.dng');
    field.dispatchEvent(new FocusEvent('blur'));
    field.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
    expect(events).toEqual([]);
  });

  it('warns before a changed extension and commits only on Rename Anyway', () => {
    const { fixture, field, events } = render({ changesExtension, idPrefix: 'grid-rename' });
    type(field, 'IMG_0001.jpg');
    press(field, 'Enter');
    fixture.detectChanges();
    const warning: HTMLElement = fixture.nativeElement.querySelector(
      '[data-testid="grid-rename-extension-warning"]',
    );
    expect(warning.textContent).toContain('stays the same format');
    expect(warning.getAttribute('role')).toBe('group');
    expect(events).toEqual([]);

    (
      fixture.nativeElement.querySelector(
        '[data-testid="grid-rename-extension-confirm"]',
      ) as HTMLButtonElement
    ).click();
    fixture.detectChanges();
    expect(events).toEqual(['commit IMG_0001.jpg']);
    expect(
      fixture.nativeElement.querySelector('[data-testid="grid-rename-extension-warning"]'),
    ).toBeNull();
  });

  it('returns to editing when the extension warning is cancelled', () => {
    const { fixture, field, events } = render({ changesExtension });
    type(field, 'IMG_0001.jpg');
    press(field, 'Enter');
    fixture.detectChanges();
    (
      fixture.nativeElement.querySelector(
        '[data-testid="rename-field-extension-cancel"]',
      ) as HTMLButtonElement
    ).click();
    fixture.detectChanges();
    expect(events).toEqual([]);
    expect(
      fixture.nativeElement.querySelector('[data-testid="rename-field-extension-warning"]'),
    ).toBeNull();
    expect(field.value).toBe('IMG_0001.jpg');
    expect(document.activeElement).toBe(field);
  });

  it('shows the host error line under the field', () => {
    const { fixture, field } = render({ errorText: 'A file with that name exists.' });
    const error: HTMLElement = fixture.nativeElement.querySelector(
      '[data-testid="rename-field-error"]',
    );
    expect(error.textContent).toContain('A file with that name exists.');
    expect(error.getAttribute('role')).toBe('alert');
    expect(field.getAttribute('aria-invalid')).toBe('true');
    fixture.componentRef.setInput('errorText', null);
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('[data-testid="rename-field-error"]')).toBeNull();
    expect(field.hasAttribute('aria-invalid')).toBe(false);
  });

  it('names each part from the host prefix', () => {
    const { field } = render({ idPrefix: 'info-filename' });
    expect(field.getAttribute('data-testid')).toBe('info-filename-field');
  });
});
