import { TestBed, type ComponentFixture } from '@angular/core/testing';
import { signal, type WritableSignal } from '@angular/core';
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { ActivatedRoute, Router, convertToParamMap } from '@angular/router';
import { of } from 'rxjs';

import { RailEditorShellComponent } from './rail-editor-shell.component';
import { LibraryStateService } from '../../state/library-state.service';
import { ImageCanvasService } from '../../components/image-canvas/image-canvas.service';
import { RawPipelineService } from '../../raw-pipeline/raw-pipeline.service';
import { XmpSerializerService } from '../../xmp/xmp-serializer.service';
import { EditorStateService } from '../../editor/editor-state.service';
import { CropSessionService } from '../../components/crop-overlay/crop-session.service';
import { LensCorrectionCapabilities } from '../../state/library-store-lens-corrections';
import { LIBRARY_BACKEND } from '../../workspace/library-backend.token';
import { defaultAdjustmentModel, type AdjustmentModel } from '../../models/adjustment-model';
import type { Asset, AssetId } from '../../models/asset';

const ASSET_ID = 'library:2026/a.dng' as AssetId;

function stubGlobals(): void {
  const observerStub = class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  };
  (globalThis as { ResizeObserver?: unknown }).ResizeObserver = observerStub;
  (globalThis as { IntersectionObserver?: unknown }).IntersectionObserver = observerStub;
  (globalThis as unknown as { ImageData: unknown }).ImageData = class {
    constructor(
      readonly data: Uint8ClampedArray,
      readonly width: number,
      readonly height: number,
    ) {}
  };
  (globalThis as unknown as { createImageBitmap: unknown }).createImageBitmap = vi.fn(() =>
    Promise.resolve({ close: vi.fn() } as unknown as ImageBitmap),
  );
}

describe('RailEditorShellComponent', () => {
  let fixture: ComponentFixture<RailEditorShellComponent>;
  let models: Map<AssetId, WritableSignal<AdjustmentModel>>;
  let compact: boolean;
  let focused: WritableSignal<Asset | null>;

  function modelFor(id: AssetId): WritableSignal<AdjustmentModel> {
    if (!models.has(id)) models.set(id, signal(defaultAdjustmentModel()));
    return models.get(id)!;
  }

  beforeEach(() => {
    vi.useFakeTimers();
    stubGlobals();
    compact = false;
    vi.stubGlobal('matchMedia', (query: string) => ({
      matches: compact && query.includes('max-width: 759px'),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    }));

    models = new Map();
    focused = signal<Asset | null>({
      id: ASSET_ID,
      filename: 'a.dng',
      width: 6240,
      height: 4160,
    } as Asset);

    const route = {
      url: of([]),
      snapshot: { paramMap: convertToParamMap({}), url: [] },
    };

    const capabilities = new LensCorrectionCapabilities();
    const stateStub = {
      resetAutoFit: capabilities.resetAutoFit.bind(capabilities),
      autoFitRevisionFor: capabilities.autoFitRevisionFor.bind(capabilities),
      backend: 'hosted',
      focusedAsset: focused,
      focusedAssetId: () => focused()?.id ?? null,
      assets: () => [focused()!].filter(Boolean),
      assetsInSelectedFolder: () => [focused()!].filter(Boolean),
      isSelecting: () => false,
      adjustmentFor: (id: AssetId) => modelFor(id),
      asShotWbFor: () => null,
      updateAdjustment: (id: AssetId, patch: Partial<AdjustmentModel>) => {
        modelFor(id).update((m) => ({ ...m, ...patch }));
      },
      selectAsset: vi.fn(),
      bytesFor: () => new Uint8Array([0x44, 0x4e, 0x47]),
      seedAsShotWhiteBalance: vi.fn(),
      seedLensCorrections: vi.fn(),
      seedLensProfile: vi.fn(),
      lensCorrectionsFor: vi.fn(() => ({ hasLensCorrections: true, lensCorrectionCaInert: false })),
      updateAssetDimensions: vi.fn(),
      openDownloadProgress: signal(null),
      flushPendingXmpWrites: vi.fn(),
      flushPendingPreviewWrites: vi.fn(),
      hydrateSelfHostedFsAsset: vi.fn(() => null),
      openSelfHostedSubfolder: vi.fn(),
    } as unknown as Partial<LibraryStateService>;

    TestBed.configureTestingModule({
      imports: [RailEditorShellComponent],
      providers: [
        XmpSerializerService,
        { provide: ActivatedRoute, useValue: route },
        { provide: Router, useValue: { navigate: vi.fn() } },
        { provide: LibraryStateService, useValue: stateStub },
        { provide: LIBRARY_BACKEND, useValue: 'hosted' },
        {
          provide: RawPipelineService,
          useValue: {
            closeNativeDetail: vi.fn(),
            deepDenoiseProgress: signal(null),
            scopeSample: signal(null),
            lensProfileStatus: signal(null),
            decode: vi.fn(() =>
              Promise.resolve({
                width: 800,
                height: 533,
                nativeWidth: 6240,
                nativeHeight: 4160,
                rgb: new Uint8Array([0x80, 0x80, 0x80]),
                asShotTemperature: 5200,
                asShotTint: 0,
              }),
            ),
          },
        },
      ],
    });
    TestBed.inject(ImageCanvasService);
    TestBed.inject(EditorStateService).bind(ASSET_ID);
    TestBed.inject(CropSessionService);
  });

  afterEach(() => {
    fixture.destroy();
    vi.unstubAllGlobals();
    vi.useRealTimers();
    TestBed.resetTestingModule();
  });

  function open(options: { compact?: boolean } = {}): HTMLElement {
    compact = options.compact ?? false;
    fixture = TestBed.createComponent(RailEditorShellComponent);
    fixture.detectChanges();
    return fixture.nativeElement;
  }

  function button(label: string): HTMLButtonElement {
    const all = fixture.nativeElement.querySelectorAll('button') as NodeListOf<HTMLButtonElement>;
    const found = [...all].find(
      (b) => (b.getAttribute('aria-label') ?? b.textContent ?? '').trim() === label,
    );
    if (!found) throw new Error(`no "${label}" button`);
    return found;
  }

  function press(label: string): void {
    button(label).click();
    fixture.detectChanges();
  }

  function pick(menu: string, entry: string): void {
    press(menu);
    const items = document.querySelectorAll<HTMLElement>('[role="menuitem"]');
    [...items].find((item) => item.textContent?.trim() === entry)!.click();
    fixture.detectChanges();
  }

  function key(name: string, target: EventTarget = document.body): void {
    target.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true }));
    fixture.detectChanges();
  }

  const panel = (): HTMLElement => fixture.nativeElement.querySelector('editor-tuning-panel');
  const title = (): string => panel().querySelector('[role="region"]')!.getAttribute('aria-label')!;
  const railLabels = (): string[] =>
    [...fixture.nativeElement.querySelectorAll('editor-rail .rail button')].map((b) =>
      (b as HTMLElement).textContent!.trim(),
    );

  it('shows five tools and More, with the Light sliders open', () => {
    const host = open();
    expect(railLabels()).toEqual(['Light', 'Color', 'Effects', 'Detail', 'Crop', 'More']);
    expect(title()).toBe('Light');
    expect(button('Light').getAttribute('aria-pressed')).toBe('true');
    expect(panel().querySelectorAll('mui-living-slider').length).toBe(7);
    expect(host.querySelector('editor-filmstrip')).toBeNull();
  });

  it('folds the panel when the open tool is pressed again', () => {
    open();
    press('Light');
    expect(panel().hidden).toBe(true);
    press('Color');
    expect(panel().hidden).toBe(false);
    expect(title()).toBe('Color');
    press('Hide adjustments');
    expect(panel().hidden).toBe(true);
  });

  it.each([
    ['Tone Curve', 'Tone Curve', 'pro-tone-curve'],
    ['Film', 'Effects', 'film-panel'],
    ['Geometry', 'Detail', 'geometry-panel'],
    ['Presets', 'Presets', 'app-presets-panel'],
    ['Mask', 'Mask', 'editor-mask-panel'],
    ['Heal', 'Heal', 'editor-retouch-panel'],
  ])('opens %s from More', (entry, heading, body) => {
    open();
    pick('More tools', entry);
    expect(title()).toBe(heading);
    expect(panel().querySelector(body)).not.toBeNull();
    expect(button('More tools').getAttribute('aria-pressed')).toBe('true');
    expect(button('Light').getAttribute('aria-pressed')).toBe('false');
  });

  it('leaves crop when another tool or panel takes over', () => {
    open();
    press('Crop');
    expect(TestBed.inject(CropSessionService).active()).toBe(true);
    expect(panel().querySelector('app-crop-toolbar')).not.toBeNull();
    pick('More tools', 'Tone Curve');
    expect(TestBed.inject(CropSessionService).active()).toBe(false);
    expect(title()).toBe('Tone Curve');
    press('Crop');
    press('Detail');
    expect(TestBed.inject(CropSessionService).active()).toBe(false);
    expect(title()).toBe('Detail');
    expect(panel().hidden).toBe(false);
  });

  it('reaches scopes, info and export from the menu', () => {
    const host = open();
    pick('More', 'Scopes');
    expect(title()).toBe('Scopes');
    pick('More', 'Info');
    expect(host.querySelector('app-info-panel')).not.toBeNull();
    pick('More', 'Export');
    const dialog = fixture.debugElement.query(
      (node) => node.nativeElement?.localName === 'app-export-dialog',
    );
    expect(dialog.componentInstance.visible()).toBe(true);
  });

  it.each([
    ['the open tool', () => press('Light'), 'Light'],
    ['another tool', () => press('Color'), 'Color'],
    ['Crop', () => press('Crop'), 'Crop'],
    ['Presets', () => pick('More tools', 'Presets'), 'Presets'],
    ['a number key', () => key('2'), 'Color'],
  ])('closes Info when %s is picked', (_, choose, heading) => {
    open();
    pick('More', 'Info');
    expect(panel().hidden).toBe(true);
    choose();
    expect(fixture.nativeElement.querySelector('app-info-panel')).toBeNull();
    expect(panel().hidden).toBe(false);
    expect(title()).toBe(heading);
  });

  it('brings a hidden panel back for a tool picked from the keyboard', () => {
    open();
    press('Hide adjustments');
    key('2');
    expect(panel().hidden).toBe(false);
    expect(title()).toBe('Color');
    pick('More', 'Scopes');
    key('1');
    expect(title()).toBe('Light');
  });

  it('hides everything on Space and steps back out with Escape', () => {
    const host = open();
    const leave = vi.spyOn(fixture.componentInstance, 'goBack').mockResolvedValue(undefined);
    key(' ');
    expect(host.classList.contains('quiet')).toBe(true);
    key('Escape');
    expect(host.classList.contains('quiet')).toBe(false);
    expect(leave).not.toHaveBeenCalled();
    key('Escape');
    expect(leave).toHaveBeenCalledOnce();
  });

  it('leaves Space to a focused control', () => {
    const host = open();
    key(' ', button('Color'));
    expect(host.classList.contains('quiet')).toBe(false);
  });

  it('offers a reset only once the group has changes', () => {
    open();
    const reset = () => panel().querySelector('[aria-label^="Reset"]') as HTMLElement | null;
    expect(reset()).toBeNull();
    modelFor(ASSET_ID).update((model) => ({ ...model, contrast: 20 }));
    fixture.detectChanges();
    reset()!.click();
    fixture.detectChanges();
    expect(modelFor(ASSET_ID)().contrast).toBe(0);
    expect(reset()).toBeNull();
  });

  it('offers no Color reset for curves without points', () => {
    open();
    press('Color');
    const reset = () => panel().querySelector('[aria-label="Reset Color adjustments"]');
    modelFor(ASSET_ID).update((model) => ({ ...model, temperature: 5150, tint: 12 }));
    fixture.detectChanges();
    expect(reset()).toBeNull();
    const colorCurveHueVsSat = { points: [[0.5, 0.7]] as [number, number][] };
    modelFor(ASSET_ID).update((model) => ({ ...model, colorCurveHueVsSat }));
    fixture.detectChanges();
    expect(reset()).not.toBeNull();
  });

  it("does not call the camera's own white balance a change", () => {
    open();
    const color = () => button('Color');
    modelFor(ASSET_ID).update((model) => ({ ...model, temperature: 5150, tint: 12 }));
    fixture.detectChanges();
    expect(color().classList).not.toContain('changed');

    modelFor(ASSET_ID).update((model) => ({ ...model, wbSource: 'Manual' }));
    fixture.detectChanges();
    expect(color().classList).toContain('changed');
  });

  it('keeps the ruler on the slider its drag started on', () => {
    open({ compact: true });
    const bar = fixture.debugElement.query(
      (node) => node.nativeElement?.localName === 'mui-drag-bar',
    );
    const state = TestBed.inject(EditorStateService);
    bar.triggerEventHandler('dragStart');
    key('2');
    bar.triggerEventHandler('valueChange', 1);
    expect(modelFor(ASSET_ID)().exposure).toBe(1);
    expect(modelFor(ASSET_ID)().temperature).toBe(defaultAdjustmentModel().temperature);
    bar.triggerEventHandler('dragEnd');
    expect(state.gestureActive()).toBe(false);
  });

  it('gives a small screen one ruler and a name for each slider', () => {
    open({ compact: true });
    expect(panel().querySelectorAll('mui-living-slider').length).toBe(0);
    const names = [...panel().querySelectorAll<HTMLElement>('[role="tab"]')];
    expect(names.map((n) => n.querySelector('span')!.textContent)).toContain('Contrast');
    names.find((n) => n.textContent!.startsWith('Contrast'))!.click();
    fixture.detectChanges();
    const ruler = panel().querySelector('mui-drag-bar [role="slider"]')!;
    expect(ruler.getAttribute('aria-label')).toBe('Contrast');
    press('Color');
    expect(panel().querySelector('editor-profile-section')).toBeNull();
    press('Profile');
    expect(panel().querySelector('editor-profile-section')).not.toBeNull();
    press('Basic');
    expect(panel().querySelector('editor-profile-section')).toBeNull();
  });
});
