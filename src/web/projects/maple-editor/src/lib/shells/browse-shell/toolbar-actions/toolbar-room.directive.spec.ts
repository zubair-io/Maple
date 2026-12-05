import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { ToolbarRoomDirective } from './toolbar-room.directive';

@Component({
  standalone: true,
  imports: [ToolbarRoomDirective],
  template: `<div
    [appToolbarRoom]="hasSelection()"
    #room="toolbarRoom"
    [attr.data-crowded]="room.crowded()"
  ></div>`,
})
class HostComponent {
  readonly hasSelection = signal(false);
}

// jsdom has no layout or ResizeObserver, so the bar's widths are set by hand
// and the observer callback is fired directly.
describe('ToolbarRoomDirective', () => {
  const realResizeObserver = globalThis.ResizeObserver;
  let notifyResize: () => void;

  beforeEach(() => {
    globalThis.ResizeObserver = class {
      constructor(callback: () => void) {
        notifyResize = callback;
      }
      observe(): void {}
      disconnect(): void {}
    } as unknown as typeof ResizeObserver;
  });

  afterEach(() => {
    globalThis.ResizeObserver = realResizeObserver;
  });

  async function render() {
    const fixture = TestBed.createComponent(HostComponent);
    const bar = (fixture.nativeElement as HTMLElement).querySelector<HTMLElement>('div')!;
    const widths = { client: 400, scroll: 300 };
    Object.defineProperty(bar, 'clientWidth', { get: () => widths.client });
    Object.defineProperty(bar, 'scrollWidth', {
      get: () => Math.max(widths.client, widths.scroll),
    });
    fixture.detectChanges();
    await fixture.whenStable();
    const resize = (client: number, scroll = widths.scroll): void => {
      widths.client = client;
      widths.scroll = scroll;
      notifyResize();
      fixture.detectChanges();
    };
    const setSelection = (selected: boolean): void => {
      fixture.componentInstance.hasSelection.set(selected);
      fixture.detectChanges();
    };
    return { crowded: () => bar.getAttribute('data-crowded'), resize, setSelection };
  }

  it('is not crowded while the row fits', async () => {
    const { crowded } = await render();
    expect(crowded()).toBe('false');
  });

  it('turns crowded once the row overflows the bar', async () => {
    const { crowded, resize } = await render();
    resize(200);
    expect(crowded()).toBe('true');
  });

  it('stays crowded until the bar regains the width the row needed', async () => {
    const { crowded, resize } = await render();
    resize(200);
    resize(250, 120);
    expect(crowded()).toBe('true');
    resize(300, 120);
    expect(crowded()).toBe('false');
  });

  it('unfolds when the row content changes, then folds again only if it still overflows', async () => {
    const { crowded, resize, setSelection } = await render();
    setSelection(true);
    resize(200, 360);
    expect(crowded()).toBe('true');
    resize(250, 120);
    expect(crowded()).toBe('true');
    setSelection(false);
    expect(crowded()).toBe('false');
    resize(250, 120);
    expect(crowded()).toBe('false');
  });
});
