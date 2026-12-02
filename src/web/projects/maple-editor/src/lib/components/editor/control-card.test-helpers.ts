// Shared set-up for the control card specs: the card over stubbed editor and
// library state, with the spies each spec asserts on.

import { vi } from 'vitest';
import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { signal } from '@angular/core';
import { ControlCardComponent } from './control-card.component';
import { EditorStateService } from '../../editor/editor-state.service';
import { LibraryStateService } from '../../state/library-state.service';
import { LensCorrectionCapabilities } from '../../state/library-store-lens-corrections';
import { defaultAdjustmentModel, type AdjustmentModel } from '../../models/adjustment-model';

export function renderControlCard(
  inputs: {
    activeGroup?: string;
    activeTool?: string | null;
    blackWhiteOn?: boolean;
    adjustment?: AdjustmentModel;
  } = {},
): {
  fixture: ComponentFixture<ControlCardComponent>;
  updateAdjustment: ReturnType<typeof vi.fn>;
  commit: ReturnType<typeof vi.fn>;
  haptic: ReturnType<typeof vi.fn>;
  beginGesture: ReturnType<typeof vi.fn>;
  endGesture: ReturnType<typeof vi.fn>;
  focusedAssetId: ReturnType<typeof signal<string | null>>;
  // Convenience passthroughs so callers that only need the rendered DOM or
  // the component instance (the colour sub-tool row tests below) don't have
  // to destructure `.fixture` first.
  nativeElement: HTMLElement;
  componentInstance: ControlCardComponent;
} {
  // Some callers (the colour sub-tool row tests below) render twice within a
  // single `it()` to compare two states — TestBed refuses a second
  // `configureTestingModule` once a prior call has instantiated a component,
  // so each `render()` starts from a clean module.
  TestBed.resetTestingModule();
  const focusedAssetId = signal<string | null>('asset-1');
  const capabilities = new LensCorrectionCapabilities();
  const adjustmentFor = vi.fn(() => signal(inputs.adjustment ?? defaultAdjustmentModel()));
  const updateAdjustment = vi.fn();
  const commit = vi.fn();
  const haptic = vi.fn();
  // onSliderChange arms the dragged tool (mirrors Apple's LivingSliderRow) —
  // stub both halves of that read/write pair so a valueChange tick doesn't
  // throw on a mock that pre-dates this exercising it.
  const armedTool = vi.fn(() => 'brightness');
  const armTool = vi.fn();
  const beginGesture = vi.fn();
  const endGesture = vi.fn();

  TestBed.configureTestingModule({
    imports: [ControlCardComponent],
    providers: [
      {
        provide: EditorStateService,
        useValue: { commit, haptic, armedTool, armTool, beginGesture, endGesture },
      },
      {
        provide: LibraryStateService,
        useValue: {
          focusedAssetId,
          adjustmentFor,
          updateAdjustment,
          lensCorrectionsFor: capabilities.for.bind(capabilities),
        },
      },
    ],
  });

  const fixture = TestBed.createComponent(ControlCardComponent);
  fixture.componentRef.setInput('activeGroup', inputs.activeGroup ?? 'light');
  if (inputs.activeTool !== undefined)
    fixture.componentRef.setInput('activeTool', inputs.activeTool);
  if (inputs.blackWhiteOn !== undefined)
    fixture.componentRef.setInput('blackWhiteOn', inputs.blackWhiteOn);
  fixture.detectChanges();
  return {
    fixture,
    updateAdjustment,
    commit,
    haptic,
    beginGesture,
    endGesture,
    focusedAssetId,
    nativeElement: fixture.nativeElement,
    componentInstance: fixture.componentInstance,
  };
}
