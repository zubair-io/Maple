// The editor's ruler wrapper: it owes the editor one undo step per drag, the
// service's own reset, and the editor's haptics for the ruler's feedback.

import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { By } from '@angular/platform-browser';
import { MuiDragBarComponent } from '@maple-ui';
import { describe, expect, it, vi } from 'vitest';
import { DragBarComponent } from './drag-bar.component';
import { EditorStateService } from './editor-state.service';

function render(acceptsEdits = true) {
  const state = {
    armedInternalValue: signal(10),
    armedDisplayValue: signal(0.4),
    armedToolAcceptsValueEdits: signal(acceptsEdits),
    fineMode: signal(false),
    setArmedInternalValue: vi.fn(),
    commit: vi.fn(),
    beginGesture: vi.fn(),
    endGesture: vi.fn(),
    resetArmedTool: vi.fn(),
    haptic: vi.fn(),
  };
  TestBed.configureTestingModule({
    providers: [{ provide: EditorStateService, useValue: state }],
  });
  const fixture = TestBed.createComponent(DragBarComponent);
  fixture.detectChanges();
  const ruler: MuiDragBarComponent = fixture.debugElement.query(
    By.directive(MuiDragBarComponent),
  ).componentInstance;
  return { fixture, state, ruler };
}

describe('DragBarComponent', () => {
  it('shows the armed internal value over the internal range and names itself with the display value', () => {
    const { fixture, ruler } = render();
    expect(ruler.value()).toBe(10);
    expect(ruler.min()).toBe(-100);
    expect(ruler.max()).toBe(100);
    const bar: HTMLElement = fixture.nativeElement.querySelector('[data-testid="editor-drag-bar"]');
    expect(bar.getAttribute('aria-label')).toBe('Drag bar marker, value 0.4');
  });

  it('writes each value change to the armed pair', () => {
    const { state, ruler } = render();
    ruler.value.set(37.5);
    expect(state.setArmedInternalValue).toHaveBeenCalledWith(37.5);
  });

  it('makes a drag one undo step', () => {
    const { state, ruler } = render();
    ruler.dragStart.emit();
    expect(state.commit).toHaveBeenCalledTimes(1);
    expect(state.beginGesture).toHaveBeenCalledTimes(1);
    state.fineMode.set(true);
    ruler.dragEnd.emit();
    expect(state.endGesture).toHaveBeenCalledTimes(1);
    expect(state.fineMode()).toBe(false);
  });

  it('plays a haptic for crossing the default, reaching an end and turning fine', () => {
    const { state, ruler } = render();
    ruler.feedback.emit('notch');
    ruler.feedback.emit('limit');
    expect(state.fineMode()).toBe(false);
    ruler.feedback.emit('selection');
    expect(state.haptic.mock.calls.map(([event]) => event)).toEqual([
      'zero-cross',
      'extreme',
      'switch',
    ]);
    expect(state.fineMode()).toBe(true);
  });

  it("leaves the reset to the service, which knows each tool's default", () => {
    const { fixture, state, ruler } = render();
    expect(ruler.resetBy()).toBe('host');
    const bar: HTMLElement = fixture.nativeElement.querySelector('[data-testid="editor-drag-bar"]');
    bar.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    expect(state.resetArmedTool).toHaveBeenCalledTimes(1);
    expect(state.setArmedInternalValue).not.toHaveBeenCalled();
  });

  it('is disabled while the armed tool takes no value edits', () => {
    const { ruler } = render(false);
    expect(ruler.disabled()).toBe(true);
  });
});
