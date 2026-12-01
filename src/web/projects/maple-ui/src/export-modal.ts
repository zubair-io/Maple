/*
 * Secondary entry point of maple-ui: the export modal on its own.
 *
 * A component used inside an `@defer` block is loaded with a dynamic import of
 * the module it was imported from. Importing it from `@maple-ui` would make
 * that the whole design system, so a deferred consumer imports it from here.
 */

export * from './lib/ui/export-modal/mui-export-modal.component';
