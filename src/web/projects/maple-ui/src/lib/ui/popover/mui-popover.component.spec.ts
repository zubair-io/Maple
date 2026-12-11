import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { MuiPopoverComponent, type MuiPopoverPlacement } from './mui-popover.component';

@Component({
  standalone: true,
  imports: [MuiPopoverComponent],
  template: `
    <div class="anchor" style="position: relative">
      <button type="button" class="trigger">Trigger</button>
      <mui-popover [open]="open()" [placement]="placement()" (closeRequested)="closeRequested()">
        <button type="button" class="inside">Inside</button>
      </mui-popover>
    </div>
  `,
})
class HostComponent {
  readonly open = signal(false);
  readonly placement = signal<MuiPopoverPlacement>('bottom');
  closeCount = 0;
  closeRequested(): void {
    this.closeCount++;
  }
}

// A popover whose content names its own entry point — the Command Menu's
// search field is the real case.
@Component({
  standalone: true,
  imports: [MuiPopoverComponent],
  template: `
    <div style="position: relative">
      <mui-popover [open]="open()">
        <input type="text" autofocus />
      </mui-popover>
    </div>
  `,
})
class AutofocusHostComponent {
  readonly open = signal(false);
}

function render(): ComponentFixture<HostComponent> {
  TestBed.configureTestingModule({ imports: [HostComponent] });
  const fixture = TestBed.createComponent(HostComponent);
  document.body.appendChild(fixture.nativeElement);
  fixture.detectChanges();
  return fixture;
}

function panel(): HTMLElement | null {
  return document.querySelector('.mui-popover');
}

type ListenerCall = Parameters<typeof document.addEventListener>;

function captureScrollCalls(calls: ListenerCall[]): ListenerCall[] {
  return calls.filter(
    ([type, , options]) =>
      type === 'scroll' && typeof options === 'object' && options.capture === true,
  );
}

function escape(): void {
  document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
}

afterEach(() => {
  TestBed.resetTestingModule();
  document.querySelectorAll('.cdk-overlay-container').forEach((el) => el.remove());
});

describe('MuiPopoverComponent', () => {
  it('renders nothing while closed and the panel once open, with the placement class applied', () => {
    const fixture = render();
    expect(panel()).toBeNull();

    fixture.componentInstance.open.set(true);
    fixture.detectChanges();

    expect(panel()?.className).toContain('placement-bottom');
  });

  it('renders the panel in the overlay container, outside any clipping ancestor', () => {
    const fixture = render();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();

    expect(fixture.nativeElement.querySelector('.mui-popover')).toBeNull();
    expect(panel()?.closest('.cdk-overlay-container')).toBeTruthy();
  });

  it('emits closeRequested on an outside click but not an inside or trigger click', () => {
    const fixture = render();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();

    panel()!.querySelector<HTMLElement>('.inside')!.click();
    fixture.nativeElement.querySelector('.trigger').click();
    expect(fixture.componentInstance.closeCount).toBe(0);

    document.body.click();
    expect(fixture.componentInstance.closeCount).toBe(1);
  });

  it('stays open when the right button comes up, and closes on a right-click outside', () => {
    const fixture = render();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();

    // The release of the right-click that opened a context menu.
    document.body.dispatchEvent(new MouseEvent('auxclick', { button: 2, bubbles: true }));
    expect(fixture.componentInstance.closeCount).toBe(0);

    // A middle click outside still counts as a click outside.
    document.body.dispatchEvent(new MouseEvent('auxclick', { button: 1, bubbles: true }));
    expect(fixture.componentInstance.closeCount).toBe(1);

    document.body.dispatchEvent(new MouseEvent('contextmenu', { button: 2, bubbles: true }));
    expect(fixture.componentInstance.closeCount).toBe(2);
  });

  it('emits closeRequested on Escape', () => {
    const fixture = render();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();

    escape();
    expect(fixture.componentInstance.closeCount).toBe(1);
  });

  it('leaves an Escape that nested content already handled alone', () => {
    const fixture = render();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();

    const event = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    event.preventDefault();
    document.body.dispatchEvent(event);
    expect(fixture.componentInstance.closeCount).toBe(0);
  });

  it('moves focus onto the panel once opened and back to the trigger once closed', async () => {
    const fixture = render();
    const trigger = fixture.nativeElement.querySelector('.trigger') as HTMLButtonElement;
    trigger.focus();

    fixture.componentInstance.open.set(true);
    fixture.detectChanges();
    await Promise.resolve();
    expect(document.activeElement).toBe(panel());

    fixture.componentInstance.open.set(false);
    fixture.detectChanges();
    expect(document.activeElement).toBe(trigger);
  });

  it('gives focus to an [autofocus] child instead of the bare panel', async () => {
    TestBed.configureTestingModule({ imports: [AutofocusHostComponent] });
    const fixture = TestBed.createComponent(AutofocusHostComponent);
    fixture.detectChanges();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();
    await Promise.resolve();
    expect(document.activeElement).toBe(panel()!.querySelector('input'));
  });

  it('stops reacting to clicks and Escape once closed again', () => {
    const fixture = render();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();

    fixture.componentInstance.open.set(false);
    fixture.detectChanges();

    document.body.click();
    escape();
    expect(fixture.componentInstance.closeCount).toBe(0);
  });

  it('stops following its anchor when destroyed while open', async () => {
    const fixture = render();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();
    await Promise.resolve();
    const remove = vi.spyOn(document, 'removeEventListener');

    fixture.destroy();
    expect(remove).toHaveBeenCalledWith('scroll', expect.any(Function), { capture: true });
    remove.mockRestore();
  });

  it('leaves no scroll listener behind when opened and closed twice in one task', async () => {
    const fixture = render();
    const add = vi.spyOn(document, 'addEventListener');
    const remove = vi.spyOn(document, 'removeEventListener');
    for (let i = 0; i < 2; i++) {
      fixture.componentInstance.open.set(true);
      fixture.detectChanges();
      fixture.componentInstance.open.set(false);
      fixture.detectChanges();
    }
    await Promise.resolve();

    expect(captureScrollCalls(add.mock.calls)).toHaveLength(
      captureScrollCalls(remove.mock.calls).length,
    );
    expect(() => document.dispatchEvent(new Event('scroll'))).not.toThrow();
    add.mockRestore();
    remove.mockRestore();
  });

  it('follows its anchor with one listener after reopening', async () => {
    const fixture = render();
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();
    await Promise.resolve();
    fixture.componentInstance.open.set(false);
    fixture.detectChanges();
    const add = vi.spyOn(document, 'addEventListener');
    const remove = vi.spyOn(document, 'removeEventListener');
    fixture.componentInstance.open.set(true);
    fixture.detectChanges();
    await Promise.resolve();

    expect(captureScrollCalls(add.mock.calls)).toHaveLength(1);
    fixture.destroy();
    expect(captureScrollCalls(remove.mock.calls)).toHaveLength(1);
    add.mockRestore();
    remove.mockRestore();
  });
});
