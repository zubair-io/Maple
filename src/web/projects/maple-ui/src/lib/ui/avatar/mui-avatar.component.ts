import { ChangeDetectionStrategy, Component, computed, input, linkedSignal } from '@angular/core';

export type MuiAvatarSize = 'xs' | 'sm' | 'md' | 'lg';
export type MuiAvatarPresence = 'online' | 'offline';

const SIZE_CLASSES: Record<MuiAvatarSize, string> = {
  xs: 'size-5 text-[9px]',
  sm: 'size-6 text-[10px]',
  md: 'size-8 text-[12px]',
  lg: 'size-11 text-[15px]',
};

const DOT_CLASSES: Record<MuiAvatarSize, string> = {
  xs: 'size-1.5',
  sm: 'size-2',
  md: 'size-2.5',
  lg: 'size-3',
};

const FALLBACK_SWATCHES = [
  'bg-primary text-text-main',
  'bg-primary-dim text-text-main',
  'bg-surface-hover text-text-main',
  'bg-warn text-bg',
  'bg-border-hi text-text-main',
] as const;

export function avatarInitials(name: string): string {
  const words = name
    .trim()
    .split(/\s+/)
    .filter((word) => word.length > 0);
  const letters = words.length > 1 ? [words[0], words[words.length - 1]] : words.slice(0, 1);
  return letters.map((word) => Array.from(word)[0].toUpperCase()).join('');
}

export function avatarSwatch(name: string): string {
  const hash = Array.from(name).reduce(
    (sum, char) => (sum * 31 + (char.codePointAt(0) ?? 0)) >>> 0,
    7,
  );
  return FALLBACK_SWATCHES[hash % FALLBACK_SWATCHES.length];
}

@Component({
  selector: 'mui-avatar',
  standalone: true,
  templateUrl: './mui-avatar.component.html',
  host: { class: 'relative inline-flex flex-none' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class MuiAvatarComponent {
  readonly name = input.required<string>();
  readonly src = input<string | null>(null);
  readonly size = input<MuiAvatarSize>('md');
  readonly presence = input<MuiAvatarPresence | null>(null);

  protected readonly photoFailed = linkedSignal({ source: this.src, computation: () => false });

  protected readonly showPhoto = computed(() => !!this.src() && !this.photoFailed());
  protected readonly initials = computed(() => avatarInitials(this.name()));
  protected readonly sizeClasses = computed(() => SIZE_CLASSES[this.size()]);
  protected readonly swatchClasses = computed(() => avatarSwatch(this.name()));
  protected readonly dotClasses = computed(() => {
    const colour = this.presence() === 'online' ? 'bg-success-text' : 'bg-text-muted';
    return `presence absolute right-0 bottom-0 rounded-full border-2 border-bg ${colour} ${DOT_CLASSES[this.size()]}`;
  });
}
