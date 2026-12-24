import { ChangeDetectionStrategy, Component, computed, input } from '@angular/core';
import { MapleIconComponent } from '@maple-ui';
import type { Asset } from '../../models/asset';

/** The quiet marks over a photo in the Transit 5.4 folder. */
@Component({
  selector: 'maple-asset-tile-marks',
  standalone: true,
  imports: [MapleIconComponent],
  templateUrl: './asset-tile-marks.component.html',
  styleUrl: './asset-tile-marks.component.scss',
  host: { class: 'pointer-events-none absolute inset-0', 'aria-hidden': 'true' },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AssetTileMarksComponent {
  readonly asset = input.required<Asset>();
  readonly picked = computed(() => this.asset().flag === 'pick');
}
