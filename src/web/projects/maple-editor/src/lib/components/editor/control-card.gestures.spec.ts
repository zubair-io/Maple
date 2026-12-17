import { describe, it, expect } from 'vitest';
import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { By } from '@angular/platform-browser';
import { signal } from '@angular/core';
import { ControlCardComponent } from './control-card.component';
import { MuiLivingSliderComponent } from '@maple-ui';
import { EditorStateService } from '../../editor/editor-state.service';
import { LibraryStateService } from '../../state/library-state.service';
import { RawPipelineService } from '../../raw-pipeline/raw-pipeline.service';
import { makeLibraryStub } from '../../editor/editor-state.test-helpers';
import { LensCorrectionCapabilities } from '../../state/library-store-lens-corrections';
import { subParamsFor } from '../../editor/tool-sub-param';
import { defaultAdjustmentModel, type AdjustmentModel } from '../../models/adjustment-model';
import { renderControlCard as render } from './control-card.test-helpers';

// #2411 — pointer-driven slider edits left Undo permanently disabled: every
// `valueChange` tick wrote straight through `LibraryStateService`, and
// nothing ever called `EditorStateService.commit()` to open an undo entry
// (the sibling `onSliderReset` / `resetGroup` handlers already did). A drag
// still must not push one undo entry PER TICK — `LivingSliderComponent`
// emits `valueChange` on every pointermove — so the fix hangs the commit off
// a `dragStart` gesture-boundary output instead of off `valueChange` itself.
describe('ControlCardComponent — pointer/keyboard slider gestures push undo entries (#2411)', () => {
  function firstSlider(fixture: ComponentFixture<ControlCardComponent>): MuiLivingSliderComponent {
    const debugEl = fixture.debugElement.query(By.directive(MuiLivingSliderComponent));
    return debugEl.componentInstance as MuiLivingSliderComponent;
  }

  // #2450: a drag is a gesture the command router can see (navigation is
  // refused while it is in flight), and its ticks are bound to the asset it
  // started on — a filmstrip switch mid-drag must not write to the new image.
  it('marks the gesture for the router and drops ticks once the focused asset changes', () => {
    const { fixture, updateAdjustment, beginGesture, endGesture, focusedAssetId } = render();
    const slider = firstSlider(fixture);
    slider.dragStart.emit();
    expect(beginGesture).toHaveBeenCalledTimes(1);
    slider.value.set(0.5);
    expect(updateAdjustment).toHaveBeenCalledTimes(1);
    focusedAssetId.set('asset-2');
    slider.value.set(0.7);
    expect(updateAdjustment).toHaveBeenCalledTimes(1);
    slider.dragEnd.emit();
    expect(endGesture).toHaveBeenCalledTimes(1);
    // Between drags a tick writes to whichever asset is focused.
    slider.value.set(0.9);
    expect(updateAdjustment).toHaveBeenCalledTimes(2);
    expect(updateAdjustment).toHaveBeenLastCalledWith('asset-2', expect.anything());
  });

  it('a drag gesture (dragStart then many valueChange ticks) commits exactly once, before the first update', () => {
    const { fixture, updateAdjustment, commit } = render({ activeGroup: 'light' });
    const order: string[] = [];
    commit.mockImplementation(() => order.push('commit'));
    updateAdjustment.mockImplementation(() => order.push('update'));

    const exposureSlider = firstSlider(fixture);
    exposureSlider.dragStart.emit();
    for (let i = 1; i <= 12; i++) exposureSlider.value.set(i * 0.1);

    expect(commit).toHaveBeenCalledTimes(1);
    expect(updateAdjustment).toHaveBeenCalledTimes(12);
    expect(order[0]).toBe('commit');
    expect(order.slice(1)).toEqual(Array(12).fill('update'));
  });

  it('two separate gestures push two commits — one per gesture, not per tick', () => {
    const { fixture, updateAdjustment, commit } = render({ activeGroup: 'light' });
    const exposureSlider = firstSlider(fixture);

    exposureSlider.dragStart.emit();
    exposureSlider.value.set(0.3);
    exposureSlider.value.set(0.5);
    exposureSlider.dragEnd.emit();

    exposureSlider.dragStart.emit();
    exposureSlider.value.set(0.8);
    exposureSlider.dragEnd.emit();

    expect(commit).toHaveBeenCalledTimes(2);
    expect(updateAdjustment).toHaveBeenCalledTimes(3);
  });

  it('names a slider gesture for the changed tool even when a different tool was armed', () => {
    const { componentInstance, commit } = render({ activeGroup: 'light' });

    componentInstance.onSliderDragStart('contrast');

    expect(commit).toHaveBeenCalledWith('adjustment', 'Contrast');
  });

  it('plays the drag bar haptics for a slider crossing its default, reaching an end and turning fine', () => {
    const { componentInstance, haptic } = render({ activeGroup: 'light' });
    componentInstance.onSliderFeedback('notch');
    componentInstance.onSliderFeedback('limit');
    componentInstance.onSliderFeedback('selection');
    expect(haptic.mock.calls.map(([event]) => event)).toEqual(['zero-cross', 'extreme', 'switch']);
  });

  it('gives each slider its tool default, so the slider can mark a modified value', () => {
    const { componentInstance } = render({ activeGroup: 'color' });
    expect(componentInstance.defaultFor('temp')).toBe(6500);
    expect(componentInstance.defaultFor('tint')).toBe(0);
  });

  it('places Richness after Saturation and records a single signed Color edit', () => {
    const { fixture, updateAdjustment, commit } = render({ activeGroup: 'color' });
    const sliders = fixture.debugElement.queryAll(By.directive(MuiLivingSliderComponent));
    const labels = sliders.map((slider) => slider.componentInstance.label());
    const index = labels.indexOf('Richness');
    expect(index).toBeGreaterThan(0);
    expect(labels[index - 1]).toBe('Saturation');
    const control = sliders[index].componentInstance as MuiLivingSliderComponent;
    expect(control.bipolar()).toBe(true);
    expect([control.min(), control.value(), control.max()]).toEqual([-100, 0, 100]);

    control.dragStart.emit();
    control.value.set(-100);
    expect(updateAdjustment).toHaveBeenLastCalledWith('asset-1', { richness: -100 });
    control.value.set(100);
    control.dragEnd.emit();
    expect(updateAdjustment).toHaveBeenLastCalledWith('asset-1', { richness: 100 });
    expect(commit).toHaveBeenCalledExactlyOnceWith('adjustment', 'Richness');
    fixture.detectChanges();
    const track = sliders[index].nativeElement.querySelector('[role="slider"]');
    expect(track.getAttribute('aria-valuetext')).toBe('+100');

    control.resetRequest.emit();
    expect(updateAdjustment).toHaveBeenLastCalledWith('asset-1', { richness: 0 });
  });

  it('manual Color sliders and resets clear AUTO provenance and preserve the other WB value', () => {
    const { componentInstance, updateAdjustment } = render({ activeGroup: 'color' });
    componentInstance.onSliderChange('temp', 5800);
    expect(updateAdjustment).toHaveBeenLastCalledWith('asset-1', {
      temperature: 5800,
      tint: 0,
      whiteBalancePreset: 'Custom',
      wbSource: 'Manual',
      wbSampleX: 0,
      wbSampleY: 0,
      wbAlgorithmVersion: 0,
    });
    componentInstance.onSliderReset('tint');
    expect(updateAdjustment).toHaveBeenLastCalledWith(
      'asset-1',
      expect.objectContaining({
        temperature: 6500,
        tint: 0,
        whiteBalancePreset: 'Custom',
        wbSource: 'Manual',
        wbAlgorithmVersion: 0,
      }),
    );
    componentInstance.resetGroup();
    expect(updateAdjustment).toHaveBeenLastCalledWith(
      'asset-1',
      expect.objectContaining({
        whiteBalancePreset: 'Custom',
        wbSource: 'Manual',
        wbSampleX: 0,
        wbSampleY: 0,
        wbAlgorithmVersion: 0,
      }),
    );
  });

  it('resets Effects sliders, grading wheels, and film in one undo boundary', () => {
    const defaults = defaultAdjustmentModel();
    const adjustment = defaultAdjustmentModel();
    adjustment.exposure = 1;
    adjustment.clarity = 5;
    for (const tool of ['vignette', 'grain', 'colorGrade'] as const) {
      for (const sub of subParamsFor(tool)) {
        (adjustment as unknown as Record<string, number>)[sub.field] = defaults[sub.field] + 1;
      }
    }
    adjustment.colorGradeBlending = 99;
    adjustment.colorGradeShadowEdge = 0.6;
    adjustment.colorGradeHighlightEdge = 0.6;
    adjustment.filmLook = 'kodak-portra-400';
    adjustment.filmStrength = 99;
    const { componentInstance, updateAdjustment, commit } = render({
      activeGroup: 'effects',
      adjustment,
    });

    componentInstance.resetGroup();

    expect(commit).toHaveBeenCalledTimes(1);
    expect(updateAdjustment).toHaveBeenCalledTimes(1);
    const model: AdjustmentModel = updateAdjustment.mock.lastCall?.[1];
    expect(model.exposure).toBeUndefined();
    expect(model.clarity).toBe(defaults.clarity);
    for (const tool of ['vignette', 'grain', 'colorGrade'] as const) {
      for (const sub of subParamsFor(tool)) {
        expect(model[sub.field]).toBe(defaults[sub.field]);
      }
    }
    expect(model.colorGradeBlending).toBe(defaults.colorGradeBlending);
    expect(model.colorGradeShadowEdge).toBe(defaults.colorGradeShadowEdge);
    expect(model.colorGradeHighlightEdge).toBe(defaults.colorGradeHighlightEdge);
    expect(model.filmLook).toBe(defaults.filmLook);
    expect(model.filmStrength).toBe(defaults.filmStrength);
  });

  it('a real Color slider replaces a named preset and Undo restores its provenance', async () => {
    const lib = makeLibraryStub();
    const focusedAssetId = signal<string | null>('asset-1');
    const capabilities = new LensCorrectionCapabilities();
    TestBed.configureTestingModule({
      imports: [ControlCardComponent],
      providers: [
        { provide: LibraryStateService, useValue: { ...lib, focusedAssetId } },
        { provide: RawPipelineService, useValue: {} },
      ],
    });
    const editor = TestBed.inject(EditorStateService);
    editor.bind('asset-1');
    await editor.applyWhiteBalancePreset('asset-1', 'Daylight');
    const preset = lib.adjustmentFor('asset-1')();
    const fixture = TestBed.createComponent(ControlCardComponent);
    fixture.componentRef.setInput('activeGroup', 'color');
    fixture.detectChanges();
    const slider = firstSlider(fixture);
    slider.dragStart.emit();
    slider.value.set(6200);
    slider.dragEnd.emit();
    expect(lib.adjustmentFor('asset-1')()).toMatchObject({
      temperature: 6200,
      tint: preset.tint,
      whiteBalancePreset: 'Custom',
      wbSource: 'Manual',
      wbAlgorithmVersion: 0,
      wbSampleX: 0,
      wbSampleY: 0,
    });
    editor.undo();
    expect(lib.adjustmentFor('asset-1')()).toEqual(preset);
  });

  it('Undo after a drag restores the pre-gesture value (real EditorStateService)', () => {
    const lib = makeLibraryStub();
    const focusedAssetId = signal<string | null>('asset-1');
    const capabilities = new LensCorrectionCapabilities();

    TestBed.configureTestingModule({
      imports: [ControlCardComponent],
      providers: [
        { provide: LibraryStateService, useValue: { ...lib, focusedAssetId } },
        { provide: RawPipelineService, useValue: {} },
      ],
    });
    const editorState = TestBed.inject(EditorStateService);
    editorState.bind('asset-1');

    const fixture = TestBed.createComponent(ControlCardComponent);
    fixture.componentRef.setInput('activeGroup', 'light');
    fixture.detectChanges();

    expect(lib.adjustmentFor('asset-1')().exposure).toBe(0);

    const exposureSlider = firstSlider(fixture);
    exposureSlider.dragStart.emit();
    for (let i = 1; i <= 5; i++) exposureSlider.value.set(i);
    expect(lib.adjustmentFor('asset-1')().exposure).toBe(5);
    exposureSlider.dragEnd.emit();

    expect(editorState.canUndo()).toBe(true);
    editorState.undo();
    expect(lib.adjustmentFor('asset-1')().exposure).toBe(0);
  });
});
