import { describe, expect, it, vi } from 'vitest';
import { editRouteCommands, viewRouteCommands } from '../../addressing/route-address';
import { HostedCameraFacts } from '../../info/hosted-camera-facts.service';
import { HOSTED_INFO_EXIF_ENABLED } from '../../info/hosted-info-exif';
import type { Asset } from '../../models/asset';
import { provideViewerBar } from './preview-screen';
import { setupFixture, STUB_ASSET } from './preview-shell.test-helpers';

const SECOND: Asset = { ...STUB_ASSET, id: 'library:2026/b.jpg', filename: '2026/b.jpg' };

function setup(options: Parameters<typeof setupFixture>[0] = {}) {
  const { fixture, ...rest } = setupFixture({
    ...options,
    photos: [STUB_ASSET, SECOND],
    providers: [provideViewerBar(), ...(options.providers ?? [])],
  });
  const page = fixture.nativeElement as HTMLElement;
  const find = <T extends HTMLElement = HTMLButtonElement>(selector: string) =>
    page.querySelector<T>(selector)!;
  const press = (key: string, from: EventTarget = document) => {
    const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
    from.dispatchEvent(event);
    fixture.detectChanges();
    return event;
  };
  const drag = (dx: number) => {
    const at = { bubbles: true, pointerId: 1, isPrimary: true, button: 0, clientY: 100 };
    const surface = find('[data-testid="preview-surface"]');
    surface.dispatchEvent(new PointerEvent('pointerdown', { ...at, clientX: 200 }));
    surface.dispatchEvent(new PointerEvent('pointerup', { ...at, clientX: 200 + dx }));
    fixture.detectChanges();
  };
  const quiet = () => find('app-viewer-bar').classList.contains('quiet');
  return { fixture, page, find, press, drag, quiet, ...rest };
}

describe('the Transit 5.4 viewer', () => {
  it('leaves only Close and the bar over the photo, with Info closed', () => {
    const { page, find } = setup({ layout: 'desktop' });
    expect(find('[data-testid="preview-filename"]').textContent).toBe('a.jpg');
    expect(page.querySelector('.preview-top-bar, .action-bar, editor-filmstrip')).toBeNull();
    expect(page.querySelector('.info-pane')).toBeNull();
  });

  it('hides the bar on a tap or Space, and never on a swipe', () => {
    const { drag, press, quiet, state } = setup();
    drag(4);
    expect(quiet()).toBe(true);
    press(' ');
    expect(quiet()).toBe(false);
    drag(-60);
    expect(quiet()).toBe(false);
    expect(state.focusNext).toHaveBeenCalledOnce();
  });

  it('steps back with Escape: the bar, then Info, then the folder', () => {
    const { find, navigate, press, quiet, page, fixture } = setup({ layout: 'desktop' });
    Object.assign(fixture.componentInstance['route'].snapshot, { queryParamMap: new Map() });
    press('i');
    press(' ');
    expect(find('.info-pane')).not.toBeNull();
    press('Escape');
    expect(quiet()).toBe(false);
    press('Escape');
    expect(page.querySelector('.info-pane')).toBeNull();
    expect(navigate).not.toHaveBeenCalled();
    press('Escape');
    expect(navigate).toHaveBeenCalledWith(['/browse']);
  });

  it('brings the bar back when Tab moves the focus', () => {
    const { press, quiet } = setup();
    press(' ');
    expect(press('Tab').defaultPrevented).toBe(false);
    expect(quiet()).toBe(false);
  });

  it('pages with the arrows from a focused star, whose Space stays its own', () => {
    const { find, press, quiet, state } = setup();
    const star = find('.stars button');
    press('ArrowRight', star);
    expect(state.focusNext).toHaveBeenCalledOnce();
    expect(press(' ', star).defaultPrevented).toBe(false);
    expect(quiet()).toBe(false);
  });

  it('rates with the stars, and clears the rating with the same star', () => {
    const { fixture, page, state } = setup();
    const third = page.querySelectorAll<HTMLButtonElement>('.stars button')[2];
    third.click();
    expect(state.setRating).toHaveBeenLastCalledWith(STUB_ASSET.id, 3);
    state.focusedAsset.set({ ...STUB_ASSET, rating: 3 });
    fixture.detectChanges();
    expect(page.querySelectorAll('.stars [aria-pressed="true"]')).toHaveLength(3);
    third.click();
    expect(state.setRating).toHaveBeenLastCalledWith(STUB_ASSET.id, 0);
  });

  it('opens another photo from the strip, and the editor from Edit', () => {
    const { find, page, navigate, state } = setup();
    const frames = page.querySelectorAll<HTMLButtonElement>('.strip button');
    expect(frames[0].getAttribute('aria-current')).toBe('true');
    frames[1].click();
    expect(state.selectAsset).toHaveBeenCalledWith(SECOND.id);
    expect(navigate).toHaveBeenLastCalledWith(viewRouteCommands(SECOND.id), {
      queryParamsHandling: 'preserve',
    });
    find('.edit').click();
    expect(navigate).toHaveBeenLastCalledWith(editRouteCommands(STUB_ASSET.id));
  });

  it("reads the camera line once the photo shows, and never keeps another photo's", async () => {
    const read = vi.fn((id: string) =>
      id === STUB_ASSET.id
        ? Promise.resolve({ camera: 'X-T5', focalLength: '23mm', iso: 160 })
        : Promise.reject(new Error('no EXIF')),
    );
    const { find, fixture, state } = setup({
      providers: [
        { provide: HOSTED_INFO_EXIF_ENABLED, useValue: true },
        { provide: HostedCameraFacts, useValue: { read } },
      ],
    });
    const line = () => find('.camera').textContent?.trim();
    expect(read).not.toHaveBeenCalled();
    fixture.componentInstance.previewUrl.set('blob:preview');
    fixture.detectChanges();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(line()).toBe('X-T5 · 23 mm · ISO 160');
    });
    state.focusedAsset.set({ ...SECOND, capturedAt: '2026-03-07T09:12:00' });
    fixture.detectChanges();
    expect(line()).toBe('');
    fixture.componentInstance.previewUrl.set('blob:second');
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(line()).toBe('Saturday 7 March');
    });
  });
});
