import { ChangeDetectionStrategy, Component } from '@angular/core';
import { MuiOverlayShellComponent, MuiSheetShellComponent } from '@maple-ui';

// Template-tier specimens — Wave 5 (#3000). Every card now renders the real
// `mui-*` shell inside a fixed 260x140 dark chip instead of the static
// region-diagram markup this tier shipped with (ported verbatim from the
// Unified Component Catalog canvas), matching every other converted tier's
// "no drift from the shipped implementation" rationale. Region content is
// placeholder blocks using token-informed surfaces — Templates have no
// content of their own, so there's nothing else to project.
@Component({
  selector: 'app-tier-templates',
  imports: [MuiOverlayShellComponent, MuiSheetShellComponent],
  templateUrl: './tier-templates.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class TierTemplatesComponent {}
