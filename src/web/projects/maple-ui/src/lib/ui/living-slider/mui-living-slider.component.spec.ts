import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { MuiLivingSliderComponent } from './mui-living-slider.component';

// A 216 px track carries a 16 px thumb, so the value spans 200 px.
function render(): { fixture: ComponentFixture<MuiLivingSliderComponent>; track: HTMLElement } {
  TestBed.configureTestingModule({ imports: [MuiLivingSliderComponent] });
  const fixture = TestBed.createComponent(MuiLivingSliderComponent);
  fixture.componentRef.setInput('label', 'Exposure');
  fixture.componentRef.setInput('value', 0);
  fixture.componentRef.setInput('min', -5);
  fixture.componentRef.setInput('max', 5);
  fixture.detectChanges();
  const track: HTMLElement = fixture.nativeElement.querySelector('.track');
  track.getBoundingClientRect = () =>
    ({ left: 0, top: 0, width: 216, height: 16, right: 216, bottom: 16 }) as DOMRect;
  // jsdom doesn't implement pointer capture.
  track.setPointerCapture = () => {};
  return { fixture, track };
}

function pointerEvent(type: string, clientX: number, pointerId = 1): PointerEvent {
  return new PointerEvent(type, { button: 0, clientX, pointerId, bubbles: true });
}

function key(track: HTMLElement, type: 'keydown' | 'keyup', name: string): void {
  track.dispatchEvent(new KeyboardEvent(type, { key: name, bubbles: true }));
}

function record(fixture: ComponentFixture<MuiLivingSliderComponent>): string[] {
  const events: string[] = [];
  const slider = fixture.componentInstance;
  slider.dragStart.subscribe(() => events.push('start'));
  slider.dragEnd.subscribe(() => events.push('end'));
  slider.feedback.subscribe((moment) => events.push(moment));
  slider.resetRequest.subscribe(() => events.push('reset-request'));
  slider.value.subscribe((value) => events.push(`value ${value}`));
  return events;
}

describe('MuiLivingSliderComponent', () => {
  it('renders the label, a readout and a rail painted with the gradient', () => {
    const { fixture } = render();
    fixture.componentRef.setInput('gradient', 'linear-gradient(90deg, #3b82f6, #f59e0b)');
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.label').textContent).toContain('Exposure');
    expect(fixture.nativeElement.querySelector('.readout').textContent.trim()).toBe('0');
    expect(fixture.nativeElement.querySelector('.rail').style.background).toContain(
      'linear-gradient',
    );
  });

  it('formats the readout from the range, or shows the host string when given one', () => {
    const { fixture } = render();
    const readout = () => fixture.nativeElement.querySelector('.readout').textContent.trim();
    fixture.componentRef.setInput('value', 1.234);
    fixture.detectChanges();
    expect(readout()).toBe('+1.23');

    fixture.componentRef.setInput('min', -100);
    fixture.componentRef.setInput('max', 100);
    fixture.componentRef.setInput('value', 41.6);
    fixture.detectChanges();
    expect(readout()).toBe('+42');

    fixture.componentRef.setInput('displayValue', '6500 K');
    fixture.detectChanges();
    expect(readout()).toBe('6500 K');
  });

  it('does not move the value when the track is touched', () => {
    const { fixture, track } = render();
    track.dispatchEvent(pointerEvent('pointerdown', 180));
    fixture.detectChanges();
    expect(fixture.componentInstance.value()).toBe(0);
  });

  it('moves the value by the distance dragged, without snapping', () => {
    const { fixture, track } = render();
    track.dispatchEvent(pointerEvent('pointerdown', 100));
    track.dispatchEvent(pointerEvent('pointermove', 113)); // +13 px of 200 px over a 10-wide range
    fixture.detectChanges();
    expect(fixture.componentInstance.value()).toBeCloseTo(0.65, 10);
  });

  it('clamps the dragged value to the range', () => {
    const { fixture, track } = render();
    track.dispatchEvent(pointerEvent('pointerdown', 100));
    track.dispatchEvent(pointerEvent('pointermove', 600));
    fixture.detectChanges();
    expect(fixture.componentInstance.value()).toBe(5);
  });

  it('nudges with the arrow keys by the step of the range and stops the event', () => {
    const { fixture, track } = render();
    fixture.componentRef.setInput('value', 1);
    fixture.detectChanges();
    const right = new KeyboardEvent('keydown', {
      key: 'ArrowRight',
      bubbles: true,
      cancelable: true,
    });
    track.dispatchEvent(right);
    expect(fixture.componentInstance.value()).toBeCloseTo(1.01, 10);
    expect(right.defaultPrevented).toBe(true);

    key(track, 'keydown', 'ArrowDown');
    key(track, 'keydown', 'ArrowLeft');
    expect(fixture.componentInstance.value()).toBeCloseTo(0.99, 10);

    fixture.componentRef.setInput('min', -100);
    fixture.componentRef.setInput('max', 100);
    fixture.componentRef.setInput('value', 10);
    fixture.detectChanges();
    key(track, 'keydown', 'ArrowUp');
    expect(fixture.componentInstance.value()).toBe(11);
  });

  it('jumps to the ends of the range with Home and End', () => {
    const { fixture, track } = render();
    key(track, 'keydown', 'End');
    expect(fixture.componentInstance.value()).toBe(5);
    key(track, 'keydown', 'Home');
    expect(fixture.componentInstance.value()).toBe(-5);
  });

  it('leaves a key press with a command modifier to the app', () => {
    const { fixture, track } = render();
    const event = new KeyboardEvent('keydown', {
      key: 'ArrowRight',
      metaKey: true,
      bubbles: true,
      cancelable: true,
    });
    track.dispatchEvent(event);
    expect(fixture.componentInstance.value()).toBe(0);
    expect(event.defaultPrevented).toBe(false);
  });

  it('resets to the default itself on a double click, as one edit', () => {
    const { fixture, track } = render();
    fixture.componentRef.setInput('defaultValue', 1.5);
    fixture.componentRef.setInput('value', 3);
    fixture.detectChanges();
    const events = record(fixture);
    track.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    expect(fixture.componentInstance.value()).toBe(1.5);
    expect(events).toEqual(['selection', 'start', 'value 1.5', 'end']);
  });

  it('does nothing on a double click when the value is already the default', () => {
    const { fixture, track } = render();
    const events = record(fixture);
    track.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    expect(events).toEqual([]);
  });

  it('only reports the request when the host resets', () => {
    const { fixture, track } = render();
    fixture.componentRef.setInput('resetBy', 'host');
    fixture.componentRef.setInput('value', 3);
    fixture.detectChanges();
    const events = record(fixture);
    track.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    expect(fixture.componentInstance.value()).toBe(3);
    expect(events).toEqual(['reset-request']);
  });

  it('marks a value that differs from the default', () => {
    const { fixture } = render();
    const root: HTMLElement = fixture.nativeElement.querySelector('.mui-living-slider');
    const readout: HTMLElement = fixture.nativeElement.querySelector('.readout');
    const thumb: HTMLElement = fixture.nativeElement.querySelector('.thumb');
    expect(root.classList.contains('is-modified')).toBe(false);
    expect(readout.classList.contains('text-text-muted')).toBe(true);
    expect(thumb.classList.contains('ring-2')).toBe(false);

    fixture.componentRef.setInput('value', 2);
    fixture.detectChanges();
    expect(root.classList.contains('is-modified')).toBe(true);
    expect(readout.classList.contains('text-primary')).toBe(true);
    expect(thumb.classList.contains('ring-2')).toBe(true);

    fixture.componentRef.setInput('defaultValue', 2);
    fixture.detectChanges();
    expect(root.classList.contains('is-modified')).toBe(false);
  });

  it('reports crossing the default and reaching an end of the range', () => {
    const { fixture, track } = render();
    fixture.componentRef.setInput('value', -1);
    fixture.detectChanges();
    const moments: string[] = [];
    fixture.componentInstance.feedback.subscribe((moment) => moments.push(moment));
    track.dispatchEvent(pointerEvent('pointerdown', 100));
    track.dispatchEvent(pointerEvent('pointermove', 110)); // -1 → -0.5
    track.dispatchEvent(pointerEvent('pointermove', 130)); // → +0.5, across the default
    track.dispatchEvent(pointerEvent('pointermove', 400)); // → the maximum
    expect(moments).toEqual(['notch', 'limit']);
  });

  it('fires one dragStart and one dragEnd around a pointer drag', () => {
    const { fixture, track } = render();
    const events: string[] = [];
    fixture.componentInstance.dragStart.subscribe(() => events.push('start'));
    fixture.componentInstance.dragEnd.subscribe(() => events.push('end'));
    track.dispatchEvent(pointerEvent('pointerdown', 100));
    track.dispatchEvent(pointerEvent('pointermove', 120));
    track.dispatchEvent(pointerEvent('pointermove', 140));
    track.dispatchEvent(pointerEvent('pointerup', 140));
    expect(events).toEqual(['start', 'end']);
  });

  it('makes a held key one edit that ends when the key is released', () => {
    const { fixture, track } = render();
    const events: string[] = [];
    fixture.componentInstance.dragStart.subscribe(() => events.push('start'));
    fixture.componentInstance.dragEnd.subscribe(() => events.push('end'));
    key(track, 'keydown', 'ArrowRight');
    key(track, 'keydown', 'ArrowRight');
    key(track, 'keydown', 'ArrowRight');
    expect(events).toEqual(['start']);
    key(track, 'keyup', 'ArrowRight');
    expect(events).toEqual(['start', 'end']);
  });

  it('ends a held-key edit when focus leaves', () => {
    const { fixture, track } = render();
    const events: string[] = [];
    fixture.componentInstance.dragStart.subscribe(() => events.push('start'));
    fixture.componentInstance.dragEnd.subscribe(() => events.push('end'));
    key(track, 'keydown', 'ArrowRight');
    track.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
    expect(events).toEqual(['start', 'end']);
  });

  it('takes no input and no focus when disabled', () => {
    const { fixture, track } = render();
    fixture.componentRef.setInput('disabled', true);
    fixture.componentRef.setInput('value', 2);
    fixture.detectChanges();
    track.dispatchEvent(pointerEvent('pointerdown', 100));
    track.dispatchEvent(pointerEvent('pointermove', 150));
    key(track, 'keydown', 'ArrowRight');
    track.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    expect(fixture.componentInstance.value()).toBe(2);
    expect(track.hasAttribute('tabindex')).toBe(false);
    expect(track.getAttribute('aria-disabled')).toBe('true');
  });

  it('draws the middle notch only when bipolar', () => {
    const { fixture } = render();
    expect(fixture.nativeElement.querySelector('.zero-notch')).toBeNull();
    fixture.componentRef.setInput('bipolar', true);
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.zero-notch')).not.toBeNull();
  });

  it('exposes slider semantics with the readout as its value text', () => {
    const { fixture, track } = render();
    fixture.componentRef.setInput('value', 2);
    fixture.detectChanges();
    expect(track.getAttribute('role')).toBe('slider');
    expect(track.getAttribute('aria-label')).toBe('Exposure');
    expect(track.getAttribute('aria-valuemin')).toBe('-5');
    expect(track.getAttribute('aria-valuemax')).toBe('5');
    expect(track.getAttribute('aria-valuenow')).toBe('2');
    expect(track.getAttribute('aria-valuetext')).toBe('+2.00');
    fixture.componentRef.setInput('ariaLabel', 'Shadows luminance');
    fixture.detectChanges();
    expect(track.getAttribute('aria-label')).toBe('Shadows luminance');
  });

  describe('fine mode', () => {
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => vi.useRealTimers());

    it('scales the rest of the drag to a quarter after a half-second hold', () => {
      const { fixture, track } = render();
      const moments: string[] = [];
      fixture.componentInstance.feedback.subscribe((moment) => moments.push(moment));
      track.dispatchEvent(pointerEvent('pointerdown', 100));
      vi.advanceTimersByTime(499);
      expect(fixture.componentInstance.fineMode()).toBe(false);
      vi.advanceTimersByTime(1);
      expect(fixture.componentInstance.fineMode()).toBe(true);
      expect(moments).toEqual(['selection']);

      track.dispatchEvent(pointerEvent('pointermove', 140)); // 40 px would be +2; fine is +0.5
      expect(fixture.componentInstance.value()).toBeCloseTo(0.5, 10);

      track.dispatchEvent(pointerEvent('pointerup', 140));
      expect(fixture.componentInstance.fineMode()).toBe(false);
    });

    it('starts from the value already shown, so entering fine mode never snaps back', () => {
      const { fixture, track } = render();
      track.dispatchEvent(pointerEvent('pointerdown', 100));
      track.dispatchEvent(pointerEvent('pointermove', 108)); // within the hold drift: +0.4
      expect(fixture.componentInstance.value()).toBeCloseTo(0.4, 10);
      vi.advanceTimersByTime(500);
      expect(fixture.componentInstance.fineMode()).toBe(true);
      expect(fixture.componentInstance.value()).toBeCloseTo(0.4, 10);
      track.dispatchEvent(pointerEvent('pointermove', 128)); // 20 px more at a quarter: +0.25
      expect(fixture.componentInstance.value()).toBeCloseTo(0.65, 10);
    });

    it('stays at normal sensitivity when the pointer moves away before the hold', () => {
      const { fixture, track } = render();
      track.dispatchEvent(pointerEvent('pointerdown', 100));
      track.dispatchEvent(pointerEvent('pointermove', 140));
      vi.advanceTimersByTime(1000);
      expect(fixture.componentInstance.fineMode()).toBe(false);
      expect(fixture.componentInstance.value()).toBeCloseTo(2, 10);
    });
  });

  it('draws the line look filled from the default to the value', () => {
    const { fixture } = render();
    fixture.componentRef.setInput('look', 'line');
    fixture.componentRef.setInput('value', 2.5);
    fixture.detectChanges();
    const fill: HTMLElement = fixture.nativeElement.querySelector('.fill');
    expect([fill.style.left, fill.style.width]).toEqual(['50%', '25%']);
  });

  it('keeps the thumb on the track when a stored value is out of range', () => {
    const { fixture } = render();
    fixture.componentRef.setInput('value', 9);
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.thumb').style.left).toBe('100%');
  });
});
