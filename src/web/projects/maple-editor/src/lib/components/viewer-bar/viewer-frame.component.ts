import { ChangeDetectionStrategy, Component, input } from '@angular/core';
import type { Asset } from '../../models/asset';
import { createAssetThumbnailUrlSignal } from '../../state/asset-thumbnail-url-signal';

/** One photo's picture in the viewer's strip, filling the button around it. */
@Component({
  selector: 'app-viewer-frame',
  standalone: true,
  templateUrl: './viewer-frame.component.html',
  styleUrl: './viewer-frame.component.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ViewerFrameComponent {
  readonly asset = input.required<Asset>();
  protected readonly url = createAssetThumbnailUrlSignal(this.asset);
}
