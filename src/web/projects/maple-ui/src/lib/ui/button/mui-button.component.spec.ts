import { TestBed } from '@angular/core/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import { MuiButtonComponent } from './mui-button.component';

function render(): ComponentFixture<MuiButtonComponent> {
  TestBed.configureTestingModule({ imports: [MuiButtonComponent] });
  const fixture = TestBed.createComponent(MuiButtonComponent);
  fixture.detectChanges();
  return fixture;
}

function button(fixture: ComponentFixture<MuiButtonComponent>): HTMLButtonElement {
  return fixture.nativeElement.querySelector('button') as HTMLButtonElement;
}

describe('MuiButtonComponent', () => {
  it('forwards the controlled region to the native button and removes it when cleared', () => {
    const fixture = render();
    expect(button(fixture).hasAttribute('aria-controls')).toBe(false);
    fixture.componentRef.setInput('ariaControls', 'preview-flag-popover');
    fixture.detectChanges();
    expect(button(fixture).getAttribute('aria-controls')).toBe('preview-flag-popover');
    expect(fixture.nativeElement.getAttribute('aria-controls')).toBeNull();
    fixture.componentRef.setInput('ariaControls', null);
    fixture.detectChanges();
    expect(button(fixture).hasAttribute('aria-controls')).toBe(false);
  });
  it('forwards descriptions and tooltip to the native control and removes them when cleared', () => {
    const fixture = render();
    const btn = button(fixture);
    expect(btn.hasAttribute('aria-describedby')).toBe(false);
    expect(btn.hasAttribute('title')).toBe(false);
    fixture.componentRef.setInput('ariaDescribedby', 'reason detail');
    fixture.componentRef.setInput('title', 'Cannot restore yet');
    fixture.detectChanges();
    expect(btn.getAttribute('aria-describedby')).toBe('reason detail');
    expect(btn.title).toBe('Cannot restore yet');
    fixture.componentRef.setInput('ariaDescribedby', null);
    fixture.componentRef.setInput('title', null);
    fixture.detectChanges();
    expect(btn.hasAttribute('aria-describedby')).toBe(false);
    expect(btn.hasAttribute('title')).toBe(false);
  });

  it('keeps the secondary outline: no static transparent border races border-border', () => {
    const fixture = render();
    const classes = button(fixture).className.split(/\s+/);
    expect(classes).toContain('border-border');
    expect(classes).not.toContain('border-transparent');
  });

  it('centres a full-width action and starts a full-width ghost row', () => {
    const fixture = render();
    fixture.componentRef.setInput('fullWidth', true);
    for (const variant of ['primary', 'secondary', 'destructive'] as const) {
      fixture.componentRef.setInput('variant', variant);
      fixture.detectChanges();
      expect(button(fixture).className).toContain('justify-center');
      expect(button(fixture).className).toContain('text-center');
    }
    fixture.componentRef.setInput('variant', 'ghost');
    fixture.detectChanges();
    expect(button(fixture).className).toContain('justify-start');
    expect(button(fixture).className).toContain('text-left');
  });

  it('renders a button with the default secondary/md variant classes', () => {
    const fixture = render();
    const btn = button(fixture);
    expect(btn.className).toContain('variant-secondary');
    expect(btn.className).toContain('size-md');
  });

  it('reflects each variant and size input as a rendered class', () => {
    const fixture = render();
    for (const variant of ['primary', 'secondary', 'ghost', 'destructive'] as const) {
      fixture.componentRef.setInput('variant', variant);
      fixture.detectChanges();
      expect(button(fixture).className).toContain(`variant-${variant}`);
    }
    for (const size of ['sm', 'md', 'lg'] as const) {
      fixture.componentRef.setInput('size', size);
      fixture.detectChanges();
      expect(button(fixture).className).toContain(`size-${size}`);
    }
  });

  it('testId is passed through onto the real button, not the host', () => {
    const fixture = render();
    fixture.componentRef.setInput('testId', 'crop-reset');
    fixture.detectChanges();
    expect(button(fixture).getAttribute('data-testid')).toBe('crop-reset');
    expect(fixture.nativeElement.getAttribute('data-testid')).toBeNull();
  });

  it('emits pressed on click', () => {
    const fixture = render();
    let emitted: MouseEvent | null = null;
    fixture.componentInstance.pressed.subscribe((e: MouseEvent) => (emitted = e));
    button(fixture).click();
    expect(emitted).not.toBeNull();
  });

  it('disabled blocks both the click handler and native interaction', () => {
    const fixture = render();
    fixture.componentRef.setInput('disabled', true);
    fixture.detectChanges();
    let emitted = false;
    fixture.componentInstance.pressed.subscribe(() => (emitted = true));
    const btn = button(fixture);
    expect(btn.disabled).toBe(true);
    btn.click();
    expect(emitted).toBe(false);
  });

  it('loading blocks clicks, marks aria-busy, and renders a spinner instead of the leading icon', () => {
    const fixture = render();
    fixture.componentRef.setInput('loading', true);
    fixture.componentRef.setInput('iconLeading', 'plus');
    fixture.detectChanges();
    const btn = button(fixture);
    expect(btn.getAttribute('aria-busy')).toBe('true');
    expect(btn.disabled).toBe(true);
    expect(fixture.nativeElement.querySelector('.spinner')).toBeTruthy();
    expect(fixture.nativeElement.querySelector('mui-icon')).toBeNull();
    let emitted = false;
    fixture.componentInstance.pressed.subscribe(() => (emitted = true));
    btn.click();
    expect(emitted).toBe(false);
  });

  it('forwards ariaExpanded to the native button as aria-expanded, omitting it when unset', () => {
    const fixture = render();
    expect(button(fixture).getAttribute('aria-expanded')).toBeNull();

    fixture.componentRef.setInput('ariaExpanded', true);
    fixture.detectChanges();
    expect(button(fixture).getAttribute('aria-expanded')).toBe('true');

    fixture.componentRef.setInput('ariaExpanded', false);
    fixture.detectChanges();
    expect(button(fixture).getAttribute('aria-expanded')).toBe('false');
  });

  it('forwards ariaPressed to the native button as aria-pressed, omitting it when unset', () => {
    const fixture = render();
    expect(button(fixture).getAttribute('aria-pressed')).toBeNull();

    fixture.componentRef.setInput('ariaPressed', true);
    fixture.detectChanges();
    expect(button(fixture).getAttribute('aria-pressed')).toBe('true');

    fixture.componentRef.setInput('ariaPressed', false);
    fixture.detectChanges();
    expect(button(fixture).getAttribute('aria-pressed')).toBe('false');
  });

  it('forwards ariaHasPopup to the native button, omitting it when unset', () => {
    const fixture = render();
    expect(button(fixture).getAttribute('aria-haspopup')).toBeNull();

    fixture.componentRef.setInput('ariaHasPopup', 'menu');
    fixture.detectChanges();
    expect(button(fixture).getAttribute('aria-haspopup')).toBe('menu');
  });

  it('active renders the colored toggle-on state; toggled renders the subtler chrome overlay', () => {
    const fixture = render();
    fixture.componentRef.setInput('active', true);
    fixture.detectChanges();
    expect(button(fixture).className).toContain('is-active');

    fixture.componentRef.setInput('active', false);
    fixture.componentRef.setInput('toggled', true);
    fixture.detectChanges();
    expect(button(fixture).className).not.toContain('is-active');
    expect(button(fixture).className).toContain('is-toggled');
  });

  it('icon-only mode hides the label and requires the caller to supply an aria-label', () => {
    const fixture = render();
    fixture.componentRef.setInput('iconOnly', true);
    fixture.componentRef.setInput('iconLeading', 'x');
    fixture.componentRef.setInput('ariaLabel', 'Close');
    fixture.detectChanges();
    const btn = button(fixture);
    expect(btn.className).toContain('icon-only');
    expect(fixture.nativeElement.querySelector('.label')).toBeNull();
    expect(btn.getAttribute('aria-label')).toBe('Close');
    expect(fixture.nativeElement.querySelector('mui-icon')).toBeTruthy();
  });

  it('focus() forwards to the native button element', () => {
    const fixture = render();
    fixture.componentInstance.focus();
    expect(document.activeElement).toBe(button(fixture));
  });
});
