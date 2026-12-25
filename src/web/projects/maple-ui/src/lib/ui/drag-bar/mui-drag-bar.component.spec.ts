import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { MuiDragBarComponent } from './mui-drag-bar.component';

function render(): { fixture: ComponentFixture<MuiDragBarComponent>; bar: HTMLElement } {
  TestBed.configureTestingModule({ imports: [MuiDragBarComponent] });
  const fixture = TestBed.createComponent(MuiDragBarComponent);
  fixture.componentRef.setInput('label', 'Straighten');
  fixture.detectChanges();
  const bar: HTMLElement = fixture.nativeElement.querySelector('.bar');
  bar.getBoundingClientRect = () =>
    ({ left: 0, top: 0, width: 200, height: 30, right: 200, bottom: 30 }) as DOMRect;
  bar.setPointerCapture = () => {};
  return { fixture, bar };
}

function pointerEvent(type: string, clientX: number, pointerId = 1): PointerEvent {
  return new PointerEvent(type, { button: 0, clientX, pointerId, bubbles: true });
}

function key(bar: HTMLElement, type: 'keydown' | 'keyup', name: string): void {
  bar.dispatchEvent(new KeyboardEvent(type, { key: name, bubbles: true }));
}

describe('MuiDragBarComponent', () => {
  it('draws 21 ticks with the middle one emphasised, a baseline and a marker', () => {
    const { fixture } = render();
    const ticks: NodeListOf<HTMLElement> = fixture.nativeElement.querySelectorAll('.tick');
    expect(ticks.length).toBe(21);
    expect(fixture.nativeElement.querySelectorAll('.tick.emphasized').length).toBe(1);
    expect(ticks[10].classList.contains('emphasized')).toBe(true);
    expect(ticks[10].classList.contains('bg-border-hi')).toBe(true);
    expect(ticks[0].classList.contains('bg-border')).toBe(true);
    expect(fixture.nativeElement.querySelector('.baseline')).not.toBeNull();
    expect(fixture.nativeElement.querySelector('.marker').classList.contains('bg-primary')).toBe(
      true,
    );
  });

  it('draws no label row', () => {
    const { fixture } = render();
    expect(fixture.nativeElement.textContent.trim()).toBe('');
  });

  it('replaces the baseline with a gradient capsule when given a gradient', () => {
    const { fixture } = render();
    fixture.componentRef.setInput('gradient', 'linear-gradient(90deg, #3b82f6, #f59e0b)');
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.baseline')).toBeNull();
    expect(fixture.nativeElement.querySelector('.rail').style.background).toContain(
      'linear-gradient',
    );
  });

  it('places the marker at the value', () => {
    const { fixture } = render();
    fixture.componentRef.setInput('value', 50);
    fixture.detectChanges();
    expect(fixture.nativeElement.querySelector('.marker').style.left).toBe('75%');
  });

  it('does not move the value when the ruler is touched', () => {
    const { fixture, bar } = render();
    bar.dispatchEvent(pointerEvent('pointerdown', 150));
    expect(fixture.componentInstance.value()).toBe(0);
  });

  it('moves the value by the distance dragged, without snapping', () => {
    const { fixture, bar } = render();
    fixture.componentRef.setInput('value', 10);
    fixture.detectChanges();
    bar.dispatchEvent(pointerEvent('pointerdown', 20));
    bar.dispatchEvent(pointerEvent('pointermove', 33)); // +13 px of 200 px over a 200-wide range
    expect(fixture.componentInstance.value()).toBeCloseTo(23, 10);
    bar.dispatchEvent(pointerEvent('pointermove', 400));
    expect(fixture.componentInstance.value()).toBe(100);
  });

  it('fires one dragStart and one dragEnd around a drag', () => {
    const { fixture, bar } = render();
    const events: string[] = [];
    fixture.componentInstance.dragStart.subscribe(() => events.push('start'));
    fixture.componentInstance.dragEnd.subscribe(() => events.push('end'));
    bar.dispatchEvent(pointerEvent('pointerdown', 100));
    bar.dispatchEvent(pointerEvent('pointermove', 120));
    bar.dispatchEvent(pointerEvent('pointerup', 120));
    expect(events).toEqual(['start', 'end']);
  });

  it('ignores a second pointer while one is dragging', () => {
    const { fixture, bar } = render();
    bar.dispatchEvent(pointerEvent('pointerdown', 100, 1));
    bar.dispatchEvent(pointerEvent('pointermove', 150, 2));
    expect(fixture.componentInstance.value()).toBe(0);
    bar.dispatchEvent(pointerEvent('pointerup', 150, 2));
    expect(fixture.componentInstance.dragging()).toBe(true);
  });

  it('nudges with the arrow keys by the step of the range, as one edit per held key', () => {
    const { fixture, bar } = render();
    const events: string[] = [];
    fixture.componentInstance.dragStart.subscribe(() => events.push('start'));
    fixture.componentInstance.dragEnd.subscribe(() => events.push('end'));
    key(bar, 'keydown', 'ArrowRight');
    key(bar, 'keydown', 'ArrowUp');
    expect(fixture.componentInstance.value()).toBe(2);
    key(bar, 'keydown', 'ArrowLeft');
    expect(fixture.componentInstance.value()).toBe(1);
    expect(events).toEqual(['start']);
    key(bar, 'keyup', 'ArrowLeft');
    expect(events).toEqual(['start', 'end']);
  });

  it('jumps to the ends of the range with Home and End', () => {
    const { fixture, bar } = render();
    key(bar, 'keydown', 'End');
    expect(fixture.componentInstance.value()).toBe(100);
    key(bar, 'keydown', 'Home');
    expect(fixture.componentInstance.value()).toBe(-100);
  });

  it('resets to the default itself on a double click', () => {
    const { fixture, bar } = render();
    fixture.componentRef.setInput('defaultValue', 25);
    fixture.componentRef.setInput('value', -40);
    fixture.detectChanges();
    const events: string[] = [];
    fixture.componentInstance.dragStart.subscribe(() => events.push('start'));
    fixture.componentInstance.dragEnd.subscribe(() => events.push('end'));
    fixture.componentInstance.feedback.subscribe((moment) => events.push(moment));
    bar.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    expect(fixture.componentInstance.value()).toBe(25);
    expect(events).toEqual(['selection', 'start', 'end']);
  });

  it('only reports the request when the host resets', () => {
    const { fixture, bar } = render();
    fixture.componentRef.setInput('resetBy', 'host');
    fixture.componentRef.setInput('value', -40);
    fixture.detectChanges();
    let requests = 0;
    fixture.componentInstance.resetRequest.subscribe(() => requests++);
    bar.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    expect(requests).toBe(1);
    expect(fixture.componentInstance.value()).toBe(-40);
  });

  it('reports crossing the default and reaching an end of the range', () => {
    const { fixture, bar } = render();
    fixture.componentRef.setInput('value', -10);
    fixture.detectChanges();
    const moments: string[] = [];
    fixture.componentInstance.feedback.subscribe((moment) => moments.push(moment));
    bar.dispatchEvent(pointerEvent('pointerdown', 100));
    bar.dispatchEvent(pointerEvent('pointermove', 105)); // -10 → -5
    bar.dispatchEvent(pointerEvent('pointermove', 120)); // → +10, across the default
    bar.dispatchEvent(pointerEvent('pointermove', 400)); // → the maximum
    expect(moments).toEqual(['notch', 'limit']);
  });

  it('names itself with the label, or with the host name when given one', () => {
    const { fixture, bar } = render();
    expect(bar.getAttribute('role')).toBe('slider');
    expect(bar.getAttribute('aria-label')).toBe('Straighten');
    expect(bar.getAttribute('aria-valuetext')).toBe('0');
    fixture.componentRef.setInput('ariaLabel', 'Drag bar marker, value 12');
    fixture.detectChanges();
    expect(bar.getAttribute('aria-label')).toBe('Drag bar marker, value 12');
  });

  it('speaks the host readout when given one', () => {
    const { fixture, bar } = render();
    fixture.componentRef.setInput('displayValue', '7.5°');
    fixture.detectChanges();
    expect(bar.getAttribute('aria-valuetext')).toBe('7.5°');
  });

  it('passes testId through as the ruler’s own data-testid', () => {
    const { fixture, bar } = render();
    fixture.componentRef.setInput('testId', 'crop-straighten');
    fixture.detectChanges();
    expect(bar.getAttribute('data-testid')).toBe('crop-straighten');
  });

  it('takes no input and no focus when disabled', () => {
    const { fixture, bar } = render();
    fixture.componentRef.setInput('disabled', true);
    fixture.detectChanges();
    bar.dispatchEvent(pointerEvent('pointerdown', 100));
    bar.dispatchEvent(pointerEvent('pointermove', 150));
    key(bar, 'keydown', 'ArrowRight');
    expect(fixture.componentInstance.value()).toBe(0);
    expect(bar.hasAttribute('tabindex')).toBe(false);
    expect(bar.getAttribute('aria-disabled')).toBe('true');
  });

  describe('fine mode', () => {
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => vi.useRealTimers());

    it('scales the rest of the drag to a quarter after a half-second hold', () => {
      const { fixture, bar } = render();
      const moments: string[] = [];
      fixture.componentInstance.feedback.subscribe((moment) => moments.push(moment));
      bar.dispatchEvent(pointerEvent('pointerdown', 100));
      vi.advanceTimersByTime(500);
      expect(fixture.componentInstance.fineMode()).toBe(true);
      expect(moments).toEqual(['selection']);
      bar.dispatchEvent(pointerEvent('pointermove', 140)); // 40 px would be +40; fine is +10
      expect(fixture.componentInstance.value()).toBeCloseTo(10, 10);
      bar.dispatchEvent(pointerEvent('pointerup', 140));
      expect(fixture.componentInstance.fineMode()).toBe(false);
    });

    it('stays at normal sensitivity when the pointer moves away before the hold', () => {
      const { fixture, bar } = render();
      bar.dispatchEvent(pointerEvent('pointerdown', 100));
      bar.dispatchEvent(pointerEvent('pointermove', 140));
      vi.advanceTimersByTime(1000);
      expect(fixture.componentInstance.fineMode()).toBe(false);
      expect(fixture.componentInstance.value()).toBeCloseTo(40, 10);
    });
  });

  it('moves a tape under a fixed marker, so dragging left raises the value', () => {
    const { fixture, bar } = render();
    fixture.componentRef.setInput('look', 'tape');
    fixture.detectChanges();
    const start = fixture.componentInstance.value();
    bar.dispatchEvent(pointerEvent('pointerdown', 100));
    bar.dispatchEvent(pointerEvent('pointermove', 60));
    bar.dispatchEvent(pointerEvent('pointerup', 60));
    expect(fixture.componentInstance.value()).toBeGreaterThan(start);
  });
});
