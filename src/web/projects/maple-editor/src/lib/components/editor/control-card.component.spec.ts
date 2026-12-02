// control-card.component.spec.ts — flyout header parity (accent group title,
// no chip row, no grab handle). The card renders identically on every
// breakpoint (#1807 Task 5 retired the phone-only close button and `closed`
// input — the card is always visible now, tablet/desktop and phone alike).

import { describe, it, expect } from 'vitest';
import { renderControlCard as render } from './control-card.test-helpers';

describe('ControlCardComponent — always visible, no closeable state (#1807 Task 5)', () => {
  it('always renders the card', () => {
    const { fixture } = render();
    expect(fixture.nativeElement.querySelector('.card')).toBeTruthy();
  });

  it('suppresses the group-chips row and shows the active group title instead', () => {
    const { fixture } = render({ activeGroup: 'color' });
    expect(fixture.nativeElement.querySelector('.group-chips')).toBeFalsy();
    const title = fixture.nativeElement.querySelector('.group-title');
    // The real casing ('Color') is the text content — the all-caps look is
    // `text-transform: uppercase` in CSS (jules perf nit: moved off a
    // `.toUpperCase()` call re-run every change-detection cycle), which
    // jsdom doesn't apply to `textContent`.
    expect(title?.textContent?.trim()).toBe('Color');
  });

  it('renders the card with sliders', () => {
    const { fixture } = render({ activeGroup: 'light' });
    expect(fixture.nativeElement.querySelector('.card')).toBeTruthy();
    expect(fixture.nativeElement.querySelector('.slider-grid')).toBeTruthy();
    expect(fixture.nativeElement.querySelectorAll('mui-living-slider').length).toBeGreaterThan(0);
  });

  it('exposes the reset button', () => {
    const { fixture } = render();
    expect(fixture.nativeElement.querySelector('.reset-btn')).toBeTruthy();
  });
});

describe('flyout header (FlyoutSliderPanel parity)', () => {
  it('shows the accent group title and no group-chip row', () => {
    const { fixture } = render({ activeGroup: 'color' });
    const el = fixture.nativeElement as HTMLElement;
    // Real casing ('Color') — the all-caps look is CSS `text-transform`,
    // which jsdom's `textContent` doesn't apply. See the identical note
    // above.
    expect(el.querySelector('.group-title')?.textContent?.trim()).toBe('Color');
    expect(el.querySelector('.group-chips')).toBeNull();
    expect(el.querySelector('.grab-handle')).toBeNull();
  });
});

// Group-parameterised (#1807 Task 4 review correction): Colour Grading's
// real group is Effects (`TOOLS_IN_GROUP.effects`), so a single Colour-only
// row containing Grade would hide itself the instant it's armed. Colour
// gets `Basic · HSL · B&W`, Effects gets `Basic · Grade · Film`, Detail
// gets `Basic · Deconv · Lens · Geometry` (#2231 / #3410 / #3414), Light gets
// no row.
describe('sub-tool row', () => {
  it('renders Basic/HSL/B&W for the colour group, Basic/Grade/Film for effects, Basic/Deconv/Lens/Geometry for detail, and nothing for light', () => {
    const colour = render({ activeGroup: 'color' });
    const colourChips = Array.from(
      (colour.nativeElement as HTMLElement).querySelectorAll('.subtool-chip'),
    ).map((n) => n.textContent!.trim());
    expect(colourChips).toEqual(['Basic', 'HSL', 'B&W']);

    const effects = render({ activeGroup: 'effects' });
    const effectsChips = Array.from(
      (effects.nativeElement as HTMLElement).querySelectorAll('.subtool-chip'),
    ).map((n) => n.textContent!.trim());
    expect(effectsChips).toEqual(['Basic', 'Grade', 'Film']);

    const light = render({ activeGroup: 'light' });
    expect((light.nativeElement as HTMLElement).querySelector('.subtool-row')).toBeNull();

    const detail = render({ activeGroup: 'detail' });
    const detailChips = Array.from(
      (detail.nativeElement as HTMLElement).querySelectorAll('.subtool-chip'),
    ).map((n) => n.textContent!.trim());
    // Geometry (#3410) joined the Detail row for the same no-primary-field
    // reason Lens is there; Deconv (#3414) for the commit-on-release reason.
    expect(detailChips).toEqual(['Basic', 'Deconv', 'Lens', 'Geometry']);
  });

  // Restores #276's dock-hiding behaviour in its new home: HSL's 24 sliders
  // are inert while Black & White is On (it drives the same 8-band Oklab
  // stage instead), so the chip that would arm them into visible existence
  // must not be offered (review finding — before this, `SUBTOOLS` listed HSL
  // unconditionally and the shell's safety-net effect visibly bounced the
  // panel body back to B&W the instant the chip was tapped).
  it('drops the HSL chip from the colour row while Black & White is On', () => {
    const bwOff = render({ activeGroup: 'color', blackWhiteOn: false });
    const bwOffChips = Array.from(
      (bwOff.nativeElement as HTMLElement).querySelectorAll('.subtool-chip'),
    ).map((n) => n.textContent!.trim());
    expect(bwOffChips).toEqual(['Basic', 'HSL', 'B&W']);

    const bwOn = render({ activeGroup: 'color', blackWhiteOn: true });
    const bwOnChips = Array.from(
      (bwOn.nativeElement as HTMLElement).querySelectorAll('.subtool-chip'),
    ).map((n) => n.textContent!.trim());
    expect(bwOnChips).toEqual(['Basic', 'B&W']);

    // Effects' row is untouched — the filter only applies to Colour's HSL
    // chip, not to the whole component.
    const effects = render({ activeGroup: 'effects', blackWhiteOn: true });
    const effectsChips = Array.from(
      (effects.nativeElement as HTMLElement).querySelectorAll('.subtool-chip'),
    ).map((n) => n.textContent!.trim());
    expect(effectsChips).toEqual(['Basic', 'Grade', 'Film']);
  });

  it('emits the same tool a dock button used to arm, in each group', () => {
    const colour = render({ activeGroup: 'color' });
    const colourEmitted: string[] = [];
    colour.componentInstance.toolChange.subscribe((t: string) => colourEmitted.push(t));
    const colourChips = (colour.nativeElement as HTMLElement).querySelectorAll('.subtool-chip');
    (colourChips[1] as HTMLButtonElement).click(); // HSL
    (colourChips[2] as HTMLButtonElement).click(); // B&W
    expect(colourEmitted).toEqual(['hsl', 'bwMix']);

    const effects = render({ activeGroup: 'effects' });
    const effectsEmitted: string[] = [];
    effects.componentInstance.toolChange.subscribe((t: string) => effectsEmitted.push(t));
    const effectsChips = (effects.nativeElement as HTMLElement).querySelectorAll('.subtool-chip');
    (effectsChips[1] as HTMLButtonElement).click(); // Grade
    expect(effectsEmitted).toEqual(['colorGrade']);
  });

  it('marks the chip matching the armed tool active, defaulting to Basic', () => {
    const hsl = render({ activeGroup: 'color', activeTool: 'hsl' });
    expect(
      (hsl.nativeElement as HTMLElement)
        .querySelector('.subtool-chip--active')
        ?.textContent?.trim(),
    ).toBe('HSL');

    const basic = render({ activeGroup: 'color', activeTool: 'temp' });
    expect(
      (basic.nativeElement as HTMLElement)
        .querySelector('.subtool-chip--active')
        ?.textContent?.trim(),
    ).toBe('Basic');

    const grade = render({ activeGroup: 'effects', activeTool: 'colorGrade' });
    expect(
      (grade.nativeElement as HTMLElement)
        .querySelector('.subtool-chip--active')
        ?.textContent?.trim(),
    ).toBe('Grade');
  });

  // `EditorStateService.armGroup` deliberately retains the currently-armed
  // tool when the target group is already the armed group (own spec:
  // "retains tool when arming the same group") — right for the dock's group
  // buttons, but this row only ever shows once the group already matches
  // (`showSubtools`), so a naive `groupChange.emit(activeGroup())` on Basic
  // would always hit that retain branch and never actually leave HSL/bwMix/
  // Grade. Basic must arm the group's first slider tool directly to be a
  // real escape hatch — verified in both rows since each group's first
  // slider tool differs (`temp` vs `clarity`).
  it('Basic arms the group’s first slider tool directly when escaping a field-less sub-tool', () => {
    const hsl = render({ activeGroup: 'color', activeTool: 'hsl' });
    const hslToolsEmitted: string[] = [];
    const hslGroupsEmitted: string[] = [];
    hsl.componentInstance.toolChange.subscribe((t: string) => hslToolsEmitted.push(t));
    hsl.componentInstance.groupChange.subscribe((g: string) => hslGroupsEmitted.push(g));
    (
      (hsl.nativeElement as HTMLElement).querySelectorAll('.subtool-chip')[0] as HTMLButtonElement
    ).click();
    expect(hslToolsEmitted).toEqual(['temp']);
    expect(hslGroupsEmitted).toEqual([]);

    const grade = render({ activeGroup: 'effects', activeTool: 'colorGrade' });
    const gradeToolsEmitted: string[] = [];
    const gradeGroupsEmitted: string[] = [];
    grade.componentInstance.toolChange.subscribe((t: string) => gradeToolsEmitted.push(t));
    grade.componentInstance.groupChange.subscribe((g: string) => gradeGroupsEmitted.push(g));
    (
      (grade.nativeElement as HTMLElement).querySelectorAll('.subtool-chip')[0] as HTMLButtonElement
    ).click();
    expect(gradeToolsEmitted).toEqual(['clarity']);
    expect(gradeGroupsEmitted).toEqual([]);
  });

  it('Basic re-affirms the active group (not a tool) when a plain slider is already armed', () => {
    const colour = render({ activeGroup: 'color', activeTool: 'temp' });
    const colourToolsEmitted: string[] = [];
    const colourGroupsEmitted: string[] = [];
    colour.componentInstance.toolChange.subscribe((t: string) => colourToolsEmitted.push(t));
    colour.componentInstance.groupChange.subscribe((g: string) => colourGroupsEmitted.push(g));
    (
      (colour.nativeElement as HTMLElement).querySelectorAll(
        '.subtool-chip',
      )[0] as HTMLButtonElement
    ).click();
    expect(colourGroupsEmitted).toEqual(['color']);
    expect(colourToolsEmitted).toEqual([]);

    const effects = render({ activeGroup: 'effects', activeTool: 'clarity' });
    const effectsToolsEmitted: string[] = [];
    const effectsGroupsEmitted: string[] = [];
    effects.componentInstance.toolChange.subscribe((t: string) => effectsToolsEmitted.push(t));
    effects.componentInstance.groupChange.subscribe((g: string) => effectsGroupsEmitted.push(g));
    (
      (effects.nativeElement as HTMLElement).querySelectorAll(
        '.subtool-chip',
      )[0] as HTMLButtonElement
    ).click();
    expect(effectsGroupsEmitted).toEqual(['effects']);
    expect(effectsToolsEmitted).toEqual([]);
  });

  // The chip row used to be marked up as a WAI-ARIA tabs pattern
  // (`role="tablist"`/`role="tab"`/`aria-selected`) without the machinery
  // that pattern requires — no `aria-controls`, no tabpanel association, no
  // roving tabindex/arrow-key nav — which misleads assistive tech (three
  // independent reviewers flagged it). It's an honest segmented control
  // instead: plain buttons with `aria-pressed` reflecting which body is
  // showing.
  it('marks the chip row as a plain button group, not a WAI-ARIA tabs pattern', () => {
    const { fixture } = render({ activeGroup: 'color', activeTool: 'hsl' });
    const el = fixture.nativeElement as HTMLElement;
    expect(el.querySelector('.subtool-row[role="tablist"]')).toBeNull();
    expect(el.querySelector('[role="tab"]')).toBeNull();
    expect(el.querySelector('[aria-selected]')).toBeNull();
  });

  it('reflects the active chip via aria-pressed, not aria-selected', () => {
    const { fixture } = render({ activeGroup: 'color', activeTool: 'hsl' });
    const chips = Array.from(
      (fixture.nativeElement as HTMLElement).querySelectorAll<HTMLButtonElement>('.subtool-chip'),
    );
    const byLabel = (label: string) => chips.find((c) => c.textContent!.trim() === label)!;
    expect(byLabel('HSL').getAttribute('aria-pressed')).toBe('true');
    expect(byLabel('Basic').getAttribute('aria-pressed')).toBe('false');
    expect(byLabel('B&W').getAttribute('aria-pressed')).toBe('false');
  });

  // Film (#2683): the Effects row's third chip, same "field-less tool
  // suppresses the plain slider grid" shape as Grade/HSL/B&W above.
  it('marks the Film chip active and suppresses the slider grid while filmLook is armed', () => {
    const { fixture } = render({ activeGroup: 'effects', activeTool: 'filmLook' });
    const el = fixture.nativeElement as HTMLElement;
    expect(el.querySelector('.slider-grid')).toBeFalsy();
    const active = el.querySelector('.subtool-chip--active');
    expect(active?.textContent?.trim()).toBe('Film');
  });

  it('emits filmLook when the Film chip is clicked', () => {
    const effects = render({ activeGroup: 'effects' });
    const emitted: string[] = [];
    effects.componentInstance.toolChange.subscribe((t: string) => emitted.push(t));
    const chips = (effects.nativeElement as HTMLElement).querySelectorAll('.subtool-chip');
    (chips[2] as HTMLButtonElement).click(); // Film
    expect(emitted).toEqual(['filmLook']);
  });
});
