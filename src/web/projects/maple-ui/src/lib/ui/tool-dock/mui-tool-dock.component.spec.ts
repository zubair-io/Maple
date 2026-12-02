import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import { MuiToolDockComponent } from './mui-tool-dock.component';
import type { MuiToolDockEntry, MuiToolDockOrientation } from './mui-tool-dock.component';

function entries(selected: readonly string[]): readonly MuiToolDockEntry[] {
  const item = (id: string, label: string, modified = false): MuiToolDockEntry => ({
    id,
    label,
    icon: 'scope',
    selected: selected.includes(id),
    modified,
    testId: `dock-${id}`,
  });
  return [
    item('light', 'Light', true),
    item('color', 'Color'),
    { divider: true },
    item('crop', 'Crop'),
  ];
}

@Component({
  standalone: true,
  imports: [MuiToolDockComponent],
  template: `
    <mui-tool-dock
      [entries]="entries()"
      [orientation]="orientation()"
      (toolSelected)="pressed.push($event)"
      (becameSelected)="became.push($event)"
    />
  `,
})
class HostComponent {
  readonly entries = signal(entries(['light']));
  readonly orientation = signal<MuiToolDockOrientation>('vertical');
  readonly pressed: string[] = [];
  readonly became: string[] = [];
}

function render(): ComponentFixture<HostComponent> {
  TestBed.configureTestingModule({ imports: [HostComponent] });
  const fixture = TestBed.createComponent(HostComponent);
  fixture.detectChanges();
  return fixture;
}

function button(fixture: ComponentFixture<HostComponent>, id: string): HTMLButtonElement {
  return fixture.nativeElement.querySelector(`[data-testid="dock-${id}"]`) as HTMLButtonElement;
}

function pressedStates(fixture: ComponentFixture<HostComponent>): (string | null)[] {
  return ['light', 'color', 'crop'].map((id) => button(fixture, id).getAttribute('aria-pressed'));
}

describe('MuiToolDockComponent', () => {
  it('is one toolbar labelled "Editor tools" with a button per item and a separator per divider', () => {
    const fixture = render();
    const dock = fixture.nativeElement.querySelector('[data-testid="tool-dock"]') as HTMLElement;

    expect(dock.getAttribute('role')).toBe('toolbar');
    expect(dock.getAttribute('aria-label')).toBe('Editor tools');
    expect(Array.from(dock.children).map((child) => child.tagName)).toEqual([
      'BUTTON',
      'BUTTON',
      'SPAN',
      'BUTTON',
    ]);
    expect(dock.querySelectorAll('[role="separator"]').length).toBe(1);
  });

  it('labels each button and shows the label under the circle', () => {
    const fixture = render();
    const crop = button(fixture, 'crop');
    expect(crop.getAttribute('aria-label')).toBe('Crop');
    expect(crop.querySelector('.label')?.textContent?.trim()).toBe('Crop');
    expect(crop.querySelector('.circle mui-icon')).toBeTruthy();
  });

  it('reports a press and leaves the selection to the host', () => {
    const fixture = render();
    button(fixture, 'crop').click();
    fixture.detectChanges();

    expect(fixture.componentInstance.pressed).toEqual(['crop']);
    expect(pressedStates(fixture)).toEqual(['true', 'false', 'false']);
  });

  it('shows whatever the host says is selected, including a group and a tool at once', () => {
    const fixture = render();
    fixture.componentInstance.entries.set(entries(['light', 'crop']));
    fixture.detectChanges();

    expect(pressedStates(fixture)).toEqual(['true', 'false', 'true']);
    expect(button(fixture, 'crop').classList).toContain('is-selected');
  });

  it('draws the modified dot only on items that hold an edit', () => {
    const fixture = render();
    expect(button(fixture, 'light').querySelector('.modified-dot')).toBeTruthy();
    expect(button(fixture, 'color').querySelector('.modified-dot')).toBeNull();
  });

  it('reports an item becoming selected, however it got there, and not on first render', () => {
    const fixture = render();
    expect(fixture.componentInstance.became).toEqual([]);

    fixture.componentInstance.entries.set(entries(['color']));
    fixture.detectChanges();
    expect(fixture.componentInstance.became).toEqual(['color']);

    fixture.componentInstance.entries.set(entries(['color', 'crop']));
    fixture.detectChanges();
    expect(fixture.componentInstance.became).toEqual(['color', 'crop']);

    fixture.componentInstance.entries.set(entries(['crop']));
    fixture.detectChanges();
    expect(fixture.componentInstance.became).toEqual(['color', 'crop']);
  });

  it('is a narrow column that scrolls up and down by default', () => {
    const fixture = render();
    const dock = fixture.nativeElement.querySelector('.mui-tool-dock') as HTMLElement;
    expect(dock.classList).not.toContain('is-horizontal');
    expect(dock.classList).toContain('overflow-y-auto');
    expect(dock.getAttribute('aria-orientation')).toBe('vertical');
  });

  it('is a full-width bar that scrolls sideways when horizontal', () => {
    const fixture = render();
    fixture.componentInstance.orientation.set('horizontal');
    fixture.detectChanges();

    const dock = fixture.nativeElement.querySelector('.mui-tool-dock') as HTMLElement;
    expect(dock.classList).toContain('is-horizontal');
    expect(dock.classList).toContain('overflow-x-auto');
    expect(dock.getAttribute('aria-orientation')).toBe('horizontal');
  });
});
