// tool-dock-accessors.spec.ts — unit tests for `dockEntries()`, the entries
// `ToolDockComponent` builds for `<mui-tool-dock>` (selected, modified and
// test id per entry). Kept apart from tool-dock.component.spec.ts's DOM-level
// specs, which confirm the template passes these entries to the dock.

import { describe, it, expect } from 'vitest';
import { TestBed, type ComponentFixture } from '@angular/core/testing';

import { ToolDockComponent } from './tool-dock.component';
import type { MuiToolDockItem } from '@maple-ui';
import type { ToolGroup, ToolId } from '../../editor/tool-model';
import { EditorStateService } from '../../editor/editor-state.service';
import { LibraryStateService } from '../../state/library-state.service';
import { defaultAdjustmentModel } from '../../models/adjustment-model';
import { signal } from '@angular/core';

const NO_FOCUS_LIBRARY_STATE = {
  focusedAssetId: () => null,
  adjustmentFor: () => signal(defaultAdjustmentModel()),
};

function itemFor(entries: ComponentFixture<ToolDockComponent>, id: string): MuiToolDockItem {
  const found = entries.componentInstance
    .dockEntries()
    .find((e): e is MuiToolDockItem => 'id' in e && e.id === id);
  expect(found, id).toBeDefined();
  return found!;
}

describe('ToolDockComponent — dockEntries() view-model', () => {
  let fixture: ComponentFixture<ToolDockComponent>;

  function renderFor(activeGroup: ToolGroup, activeTool: ToolId | null, curveOpen = false): void {
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      imports: [ToolDockComponent],
      providers: [
        { provide: LibraryStateService, useValue: NO_FOCUS_LIBRARY_STATE },
        { provide: EditorStateService, useValue: { haptic: () => undefined } },
      ],
    });
    fixture = TestBed.createComponent(ToolDockComponent);
    fixture.componentRef.setInput('activeGroup', activeGroup);
    fixture.componentRef.setInput('activeTool', activeTool);
    fixture.componentRef.setInput('curveOpen', curveOpen);
    fixture.detectChanges();
  }

  it('names group entries by their group and the rest by their id', () => {
    renderFor('light', null);
    expect(itemFor(fixture, 'light').testId).toBe('editor-dock-group-light');
    expect(itemFor(fixture, 'curve').testId).toBe('editor-dock-tool-curve');
    expect(itemFor(fixture, 'heal').testId).toBe('editor-dock-tool-heal');
  });

  it('a group entry is selected only while its group is active and no dock tool is armed', () => {
    renderFor('light', null);
    expect(itemFor(fixture, 'light').selected).toBe(true);
    expect(itemFor(fixture, 'color').selected).toBe(false);
  });

  it('a panel entry is selected from curveOpen, independent of the active group', () => {
    renderFor('light', null, true);
    expect(itemFor(fixture, 'curve').selected).toBe(true);
    expect(itemFor(fixture, 'light').selected).toBe(true);
  });
});
