import { TestBed } from '@angular/core/testing';
import { MuiAvatarComponent, avatarInitials, avatarSwatch } from './mui-avatar.component';

describe('MuiAvatarComponent', () => {
  function render(inputs: Record<string, unknown>) {
    const fixture = TestBed.createComponent(MuiAvatarComponent);
    Object.entries(inputs).forEach(([key, value]) => fixture.componentRef.setInput(key, value));
    fixture.detectChanges();
    return { fixture, host: fixture.nativeElement as HTMLElement };
  }

  it('takes initials from the first and last words', () => {
    expect(avatarInitials('Jane Doe')).toBe('JD');
    expect(avatarInitials('  ada  ')).toBe('A');
    expect(avatarInitials('Mary Ann van Dyke')).toBe('MD');
  });

  it('derives the same swatch from the same name every time', () => {
    expect(avatarSwatch('Jane Doe')).toBe(avatarSwatch('Jane Doe'));
  });

  it('shows initials announced by the full name when there is no photo', () => {
    const { host } = render({ name: 'Jane Doe' });
    const swatch = host.querySelector('[role="img"]')!;
    expect(swatch.textContent?.trim()).toBe('JD');
    expect(swatch.getAttribute('aria-label')).toBe('Jane Doe');
    expect(host.querySelector('img')).toBeNull();
  });

  it('shows the photo, then falls back to initials when it fails to load', () => {
    const { fixture, host } = render({ name: 'Jane Doe', src: 'https://example.test/jane.jpg' });
    const img = host.querySelector('img')!;
    expect(img.getAttribute('alt')).toBe('Jane Doe');
    img.dispatchEvent(new Event('error'));
    fixture.detectChanges();
    expect(host.querySelector('img')).toBeNull();
    expect(host.textContent?.trim()).toBe('JD');
  });

  it('tries a new photo after a failed one', () => {
    const { fixture, host } = render({ name: 'Jane Doe', src: 'https://example.test/a.jpg' });
    host.querySelector('img')!.dispatchEvent(new Event('error'));
    fixture.detectChanges();
    fixture.componentRef.setInput('src', 'https://example.test/b.jpg');
    fixture.detectChanges();
    expect(host.querySelector('img')?.getAttribute('src')).toBe('https://example.test/b.jpg');
  });

  it('labels the presence dot', () => {
    const { host } = render({ name: 'Jane Doe', presence: 'online' });
    expect(host.querySelector('.presence')?.getAttribute('aria-label')).toBe('online');
  });

  it('sizes the circle from the size input', () => {
    const { host } = render({ name: 'Jane Doe', size: 'lg' });
    expect(host.querySelector('.mui-avatar')?.classList).toContain('size-11');
  });
});
