import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { afterEach, describe, expect, it } from 'vitest';

import { MuiDialogComponent } from './mui-dialog.component';

function render(): ComponentFixture<MuiDialogComponent> {
  TestBed.configureTestingModule({ imports: [MuiDialogComponent] });
  const fixture = TestBed.createComponent(MuiDialogComponent);
  fixture.componentRef.setInput('title', 'Delete page?');
  fixture.componentRef.setInput('open', true);
  fixture.detectChanges();
  return fixture;
}

function query(selector: string): HTMLElement {
  return document.querySelector(selector) as HTMLElement;
}

afterEach(() => {
  TestBed.resetTestingModule();
  document.querySelectorAll('.cdk-overlay-container').forEach((el) => el.remove());
});

describe('MuiDialogComponent', () => {
  it('renders nothing when closed', () => {
    const fixture = render();
    fixture.componentRef.setInput('open', false);
    fixture.detectChanges();
    expect(query('.mui-dialog-scrim')).toBeNull();
  });

  it('emits confirmed with the prompt value on Confirm', () => {
    const fixture = render();
    fixture.componentRef.setInput('variant', 'prompt');
    fixture.componentRef.setInput('promptValue', 'Renamed roll');
    fixture.detectChanges();

    const confirmed: string[] = [];
    fixture.componentInstance.confirmed.subscribe((v) => confirmed.push(v));
    const buttons = document.querySelectorAll('.actions button');
    (buttons[1] as HTMLButtonElement).click();
    expect(confirmed).toEqual(['Renamed roll']);
  });

  it('emits dismissed on Cancel click, scrim click, and Escape', () => {
    const fixture = render();
    let dismissedCount = 0;
    fixture.componentInstance.dismissed.subscribe(() => dismissedCount++);

    const buttons = document.querySelectorAll('.actions button');
    (buttons[0] as HTMLButtonElement).click();
    expect(dismissedCount).toBe(1);

    (query('.mui-dialog-scrim') as HTMLElement).click();
    expect(dismissedCount).toBe(2);

    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(dismissedCount).toBe(3);
  });

  it('clicking inside the panel does not dismiss (scrim-only outside click)', () => {
    const fixture = render();
    let dismissedCount = 0;
    fixture.componentInstance.dismissed.subscribe(() => dismissedCount++);
    (query('.mui-dialog') as HTMLElement).click();
    expect(dismissedCount).toBe(0);
  });

  it('omits the prompt input for the confirm variant', () => {
    const fixture = render();
    expect(query('.mui-dialog mui-input')).toBeNull();
  });

  it('renders role="dialog" normally and role="alertdialog" when destructive', () => {
    const fixture = render();
    expect(query('.mui-dialog').getAttribute('role')).toBe('dialog');

    fixture.componentRef.setInput('destructive', true);
    fixture.detectChanges();
    expect(query('.mui-dialog').getAttribute('role')).toBe('alertdialog');
  });

  it('shows an inline errorMessage when set', () => {
    const fixture = render();
    expect(query('.error-message')).toBeNull();

    fixture.componentRef.setInput('errorMessage', 'Permission denied');
    fixture.detectChanges();
    expect(query('.error-message').textContent).toContain('Permission denied');
  });

  it('busy disables both actions and guards Cancel/Confirm/Escape/scrim from firing', () => {
    const fixture = render();
    fixture.componentRef.setInput('busy', true);
    fixture.detectChanges();

    const buttons = document.querySelectorAll('.actions button');
    expect((buttons[0] as HTMLButtonElement).disabled).toBe(true);
    expect((buttons[1] as HTMLButtonElement).disabled).toBe(true);

    let dismissedCount = 0;
    let confirmedCount = 0;
    fixture.componentInstance.dismissed.subscribe(() => dismissedCount++);
    fixture.componentInstance.confirmed.subscribe(() => confirmedCount++);

    fixture.componentInstance.cancel();
    fixture.componentInstance.confirm();
    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    (query('.mui-dialog-scrim') as HTMLElement).click();

    expect(dismissedCount).toBe(0);
    expect(confirmedCount).toBe(0);
  });

  it('a destructive dialog focuses the Cancel button on open instead of the panel', async () => {
    const fixture = render();
    fixture.componentRef.setInput('destructive', true);
    fixture.componentRef.setInput('open', false);
    fixture.detectChanges();
    fixture.componentRef.setInput('open', true);
    fixture.detectChanges();
    await new Promise((resolve) => queueMicrotask(() => resolve(undefined)));

    const cancelButton = document.querySelectorAll('.actions button')[0];
    expect(document.activeElement).toBe(cancelButton);
  });

  it('renders in the overlay container with a focus trap around the panel', () => {
    render();
    const panel = query('.mui-dialog');
    expect(panel.closest('.cdk-overlay-container')).toBeTruthy();
    expect(panel.previousElementSibling?.classList).toContain('cdk-focus-trap-anchor');
  });
});
