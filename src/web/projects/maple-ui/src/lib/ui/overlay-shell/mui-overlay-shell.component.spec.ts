import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { afterEach, describe, expect, it } from 'vitest';

import { MuiOverlayShellComponent } from './mui-overlay-shell.component';

@Component({
  standalone: true,
  imports: [MuiOverlayShellComponent],
  template: `
    <button type="button" class="trigger">Open export</button>
    <mui-overlay-shell
      [open]="open()"
      [size]="'lg'"
      ariaLabel="Export"
      [contained]="contained()"
      (dismissed)="dismissedCount = dismissedCount + 1"
    >
      <div slot="header" class="header-probe">Export</div>
      <div class="body-probe">
        <button type="button" class="first-btn">First</button>
        <button type="button" class="last-btn">Last</button>
      </div>
      <div slot="footer" class="footer-probe">Actions</div>
    </mui-overlay-shell>
  `,
})
class HostComponent {
  readonly open = signal(true);
  readonly contained = signal(false);
  dismissedCount = 0;
}

function render(): { fixture: ComponentFixture<HostComponent>; host: HostComponent } {
  TestBed.configureTestingModule({ imports: [HostComponent] });
  const fixture = TestBed.createComponent(HostComponent);
  fixture.detectChanges();
  return { fixture, host: fixture.componentInstance };
}

function query(selector: string): HTMLElement {
  return document.querySelector(selector) as HTMLElement;
}

afterEach(() => {
  TestBed.resetTestingModule();
  document.querySelectorAll('.cdk-overlay-container').forEach((el) => el.remove());
});

describe('MuiOverlayShellComponent', () => {
  it('renders nothing when closed', () => {
    const { fixture, host } = render();
    host.open.set(false);
    fixture.detectChanges();
    expect(query('.mui-overlay-shell-scrim')).toBeNull();
  });

  it('projects header, body, and footer into their own regions', () => {
    const { fixture } = render();
    const el = document.body;
    expect(el.querySelector('.header .header-probe')).not.toBeNull();
    expect(el.querySelector('.body .body-probe')).not.toBeNull();
    expect(el.querySelector('.footer .footer-probe')).not.toBeNull();
  });

  it('applies the size class', () => {
    const { fixture } = render();
    expect(query('.mui-overlay-shell.size-lg')).not.toBeNull();
  });

  it('emits dismissed on scrim click and Escape, not on a click inside the panel', () => {
    const { fixture, host } = render();
    (query('.mui-overlay-shell') as HTMLElement).click();
    expect(host.dismissedCount).toBe(0);

    (query('.mui-overlay-shell-scrim') as HTMLElement).click();
    expect(host.dismissedCount).toBe(1);

    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(host.dismissedCount).toBe(2);
  });

  // CDK's trap decides what is tabbable from layout, which jsdom lacks; the
  // wrap itself is checked in a browser. Here: the trap's anchors surround
  // the panel.
  it('surrounds the panel with a focus trap', () => {
    render();
    const panel = query('.mui-overlay-shell');
    expect(panel.previousElementSibling?.classList).toContain('cdk-focus-trap-anchor');
    expect(panel.nextElementSibling?.classList).toContain('cdk-focus-trap-anchor');
  });

  it('returns keyboard focus to the trigger after the modal closes', async () => {
    const { fixture, host } = render();
    host.open.set(false);
    fixture.detectChanges();
    const trigger = query('.trigger') as HTMLButtonElement;
    trigger.focus();

    host.open.set(true);
    fixture.detectChanges();
    await Promise.resolve();
    expect(document.activeElement).toBe(query('[role="dialog"]'));

    host.open.set(false);
    fixture.detectChanges();
    await Promise.resolve();
    expect(document.activeElement).toBe(trigger);
  });

  it('renders in contained mode without the fixed scrim class', () => {
    const { fixture, host } = render();
    host.contained.set(true);
    fixture.detectChanges();
    expect(query('.mui-overlay-shell-scrim.contained')).not.toBeNull();
  });
});
