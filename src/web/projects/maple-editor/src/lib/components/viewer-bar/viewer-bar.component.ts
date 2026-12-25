import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { MuiIconComponent } from '@maple-ui';
import { HostedCameraFacts } from '../../info/hosted-camera-facts.service';
import { HOSTED_INFO_EXIF_ENABLED } from '../../info/hosted-info-exif';
import type { Asset, AssetId } from '../../models/asset';
import { basenameOf } from '../../shells/shell-helpers';
import { viewerCaption } from './viewer-caption';
import { ViewerFrameComponent } from './viewer-frame.component';

const STARS = [1, 2, 3, 4, 5];

/** Everything over the photo in the Transit 5.4 viewer: a round Close, and a
 * bar at the foot with the photo's name and camera line, the folder's photos,
 * its stars and Edit. The camera line opens Info. */
@Component({
  selector: 'app-viewer-bar',
  standalone: true,
  imports: [MuiIconComponent, ViewerFrameComponent],
  templateUrl: './viewer-bar.component.html',
  styleUrl: './viewer-bar.component.scss',
  host: { '[class.quiet]': 'quiet()' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ViewerBarComponent {
  readonly asset = input.required<Asset | null>();
  readonly photos = input.required<readonly Asset[]>();
  readonly quiet = input(false);
  readonly infoOpen = input(false);
  /** The photo is on screen, so its file may be read for the camera line. */
  readonly settled = input(false);
  /** The photo's edits could not be read, so nothing may be saved over them. */
  readonly locked = input(false);

  readonly close = output<void>();
  readonly info = output<void>();
  readonly openPhoto = output<AssetId>();
  readonly rate = output<number>();
  readonly edit = output<void>();

  private readonly hostedFacts = inject(HOSTED_INFO_EXIF_ENABLED, { optional: true })
    ? inject(HostedCameraFacts)
    : null;
  private readonly strip = viewChild<ElementRef<HTMLElement>>('strip');
  private readonly read = signal<{ id: AssetId; facts: Partial<Asset> } | null>(null);

  protected readonly stars = STARS;
  protected readonly id = computed(() => this.asset()?.id);
  protected readonly rating = computed(() => this.asset()?.rating ?? 0);
  protected readonly name = computed(() => basenameOf(this.asset()?.filename ?? ''));
  /** Blank until the camera is known, so the line is written once. */
  protected readonly caption = computed(() => {
    const asset = this.asset();
    if (!asset) return '';
    if (!this.hostedFacts) return viewerCaption(asset);
    const read = this.read();
    return read?.id === asset.id ? viewerCaption({ ...asset, ...read.facts }) : '';
  });

  constructor() {
    effect((onCleanup) => {
      const id = this.id();
      if (!id || !this.settled() || !this.hostedFacts) return;
      const current = { live: true };
      onCleanup(() => (current.live = false));
      void this.hostedFacts
        .read(id)
        .catch(() => ({}))
        .then((facts) => {
          if (current.live) this.read.set({ id, facts });
        });
    });
    effect(() => {
      const id = this.id();
      const strip = this.strip()?.nativeElement;
      this.photos();
      if (!id || !strip) return;
      requestAnimationFrame(() =>
        strip
          .querySelector('[aria-current="true"]')
          ?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' }),
      );
    });
  }

  protected scroll(event: WheelEvent): void {
    const strip = this.strip()?.nativeElement;
    if (strip && event.deltaX === 0) strip.scrollLeft += event.deltaY;
  }
}
