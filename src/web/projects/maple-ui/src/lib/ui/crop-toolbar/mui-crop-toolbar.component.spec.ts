import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import { MuiCropToolbarComponent } from './mui-crop-toolbar.component';
import type { MuiCropPreset } from './mui-crop-toolbar.component';

const PRESETS: readonly MuiCropPreset[] = [
  { id: 'free', label: 'Free' },
  { id: '1:1', label: '1:1' },
  { id: '16:9', label: '16:9', disabled: true },
];

@Component({
  standalone: true,
  imports: [MuiCropToolbarComponent],
  template: `
    <mui-crop-toolbar
      [presets]="presets"
      [selectedPresetId]="selected()"
      [(angle)]="angle"
      [canReset]="canReset()"
      [idPrefix]="idPrefix()"
      (presetSelected)="events.push('preset:' + $event)"
      (straightenStarted)="events.push('start')"
      (straightenEnded)="events.push('end')"
      (resetRequested)="events.push('reset')"
      (doneRequested)="events.push('done')"
    />
  `,
})
class HostComponent {
  readonly presets = PRESETS;
  readonly selected = signal('free');
  readonly angle = signal(0);
  readonly canReset = signal(true);
  readonly idPrefix = signal('crop');
  readonly events: string[] = [];
}

function render(): ComponentFixture<HostComponent> {
  TestBed.configureTestingModule({ imports: [HostComponent] });
  const fixture = TestBed.createComponent(HostComponent);
  fixture.detectChanges();
  return fixture;
}

function byTestId<T extends HTMLElement>(fixture: ComponentFixture<HostComponent>, id: string): T {
  return fixture.nativeElement.querySelector(`[data-testid="${id}"]`) as T;
}

function pointerEvent(type: string, clientX: number): PointerEvent {
  return new PointerEvent(type, { button: 0, clientX, pointerId: 1, bubbles: true });
}

function straightenBar(fixture: ComponentFixture<HostComponent>): HTMLElement {
  const bar = byTestId<HTMLElement>(fixture, 'crop-straighten');
  bar.getBoundingClientRect = () =>
    ({ left: 0, top: 0, width: 200, height: 20, right: 200, bottom: 20 }) as DOMRect;
  bar.setPointerCapture = () => {};
  return bar;
}

describe('MuiCropToolbarComponent', () => {
  it('draws the host presets in two rows: presets above, straighten with Reset and Done below', () => {
    const fixture = render();
    const toolbar = byTestId<HTMLElement>(fixture, 'crop-toolbar');
    expect(Array.from(toolbar.children).map((row) => row.classList[0])).toEqual([
      'aspect-row',
      'controls',
    ]);
    const chips = byTestId<HTMLElement>(fixture, 'crop-aspect-row').querySelectorAll('button');
    expect(Array.from(chips).map((chip) => chip.textContent?.trim())).toEqual([
      'Free',
      '1:1',
      '16:9',
    ]);
  });

  it('marks exactly the preset the host says is selected', () => {
    const fixture = render();
    const pressed = () =>
      PRESETS.map((p) =>
        byTestId<HTMLElement>(fixture, `crop-aspect-${p.id}`).getAttribute('aria-pressed'),
      );
    expect(pressed()).toEqual(['true', 'false', 'false']);

    fixture.componentInstance.selected.set('1:1');
    fixture.detectChanges();
    expect(pressed()).toEqual(['false', 'true', 'false']);
    expect(byTestId<HTMLElement>(fixture, 'crop-aspect-1:1').classList).toContain('is-selected');
  });

  it('reports a preset press and leaves the selection to the host', () => {
    const fixture = render();
    byTestId<HTMLButtonElement>(fixture, 'crop-aspect-1:1').click();
    fixture.detectChanges();

    expect(fixture.componentInstance.events).toEqual(['preset:1:1']);
    expect(byTestId<HTMLElement>(fixture, 'crop-aspect-free').getAttribute('aria-pressed')).toBe(
      'true',
    );
  });

  it('takes no press on a preset the host disabled', () => {
    const fixture = render();
    byTestId<HTMLButtonElement>(fixture, 'crop-aspect-16:9').click();
    expect(fixture.componentInstance.events).toEqual([]);
  });

  it('labels each preset "Aspect" and its label', () => {
    const fixture = render();
    expect(byTestId<HTMLElement>(fixture, 'crop-aspect-1:1').getAttribute('aria-label')).toBe(
      'Aspect 1:1',
    );
  });

  it('straightens relative to where the drag starts and reports the start and end of the drag', () => {
    const fixture = render();
    const bar = straightenBar(fixture);

    bar.dispatchEvent(pointerEvent('pointerdown', 100));
    bar.dispatchEvent(pointerEvent('pointermove', 180));
    fixture.detectChanges();

    expect(fixture.componentInstance.angle()).toBeCloseTo(36, 10);
    expect(fixture.componentInstance.events).toEqual(['start']);
    expect(fixture.nativeElement.querySelector('.straighten-readout').textContent.trim()).toBe(
      '36.0°',
    );
    expect(bar.getAttribute('aria-valuetext')).toBe('36.0°');

    bar.dispatchEvent(pointerEvent('pointerup', 180));
    expect(fixture.componentInstance.events).toEqual(['start', 'end']);
  });

  it('follows the host angle to one decimal', () => {
    const fixture = render();
    fixture.componentInstance.angle.set(7.46);
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.straighten-readout').textContent.trim()).toBe(
      '7.5°',
    );
  });

  it('reports Reset without changing the angle or the selection itself', () => {
    const fixture = render();
    fixture.componentInstance.angle.set(12);
    fixture.componentInstance.selected.set('1:1');
    fixture.detectChanges();

    byTestId<HTMLButtonElement>(fixture, 'crop-reset').click();
    fixture.detectChanges();

    expect(fixture.componentInstance.events).toEqual(['reset']);
    expect(fixture.componentInstance.angle()).toBe(12);
    expect(byTestId<HTMLElement>(fixture, 'crop-aspect-1:1').getAttribute('aria-pressed')).toBe(
      'true',
    );
  });

  it('disables Reset when the host has nothing to reset', () => {
    const fixture = render();
    fixture.componentInstance.canReset.set(false);
    fixture.detectChanges();

    const reset = byTestId<HTMLButtonElement>(fixture, 'crop-reset');
    expect(reset.disabled).toBe(true);
    reset.click();
    expect(fixture.componentInstance.events).toEqual([]);
  });

  it('keeps Done enabled and reports it', () => {
    const fixture = render();
    fixture.componentInstance.canReset.set(false);
    fixture.detectChanges();

    const done = byTestId<HTMLButtonElement>(fixture, 'crop-done');
    expect(done.disabled).toBe(false);
    expect(done.getAttribute('aria-label')).toBe('Done cropping');
    done.click();
    expect(fixture.componentInstance.events).toEqual(['done']);
  });

  it('builds every identifier from the host prefix', () => {
    const fixture = render();
    fixture.componentInstance.idPrefix.set('editor-crop');
    fixture.detectChanges();

    for (const suffix of ['toolbar', 'aspect-row', 'aspect-free', 'straighten', 'reset', 'done']) {
      expect(byTestId(fixture, `editor-crop-${suffix}`), suffix).toBeTruthy();
    }
  });
});
