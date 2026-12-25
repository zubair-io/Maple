import {
  ApplicationConfig,
  inject,
  isDevMode,
  provideAppInitializer,
  provideZonelessChangeDetection,
} from '@angular/core';
import { provideRouter, withInMemoryScrolling, withRouterConfig } from '@angular/router';
import { provideHttpClient, withFetch } from '@angular/common/http';
import { provideServiceWorker } from '@angular/service-worker';
import {
  AppUpdateService,
  UiStallLogService,
  provideFolderScreen,
  provideHostedWorkspace,
  provideViewerBar,
  rememberRustGridChoice,
} from '@maple-editor';
import { routes } from './app.routes';

// Hosted: browser-only build. No server; offline support via service worker.
export const appConfig: ApplicationConfig = {
  providers: [
    provideZonelessChangeDetection(),
    provideRouter(
      routes,
      withInMemoryScrolling({ scrollPositionRestoration: 'enabled' }),
      withRouterConfig({ paramsInheritanceStrategy: 'always' }),
    ),
    provideHttpClient(withFetch()),
    provideHostedWorkspace(),
    provideFolderScreen(),
    provideViewerBar(),
    provideServiceWorker('ngsw-worker.js', {
      enabled: !isDevMode() && !window.location.pathname.startsWith('/connect/google-drive'),
      registrationStrategy: 'registerWhenStable:30000',
    }),
    // Background app-update flow: detect a freshly-downloaded version, toast
    // the user, and hard-navigate onto the new build on the next route change.
    provideAppInitializer(() => {
      if (!window.location.pathname.startsWith('/connect/google-drive'))
        inject(AppUpdateService).init();
    }),
    provideAppInitializer(() => inject(UiStallLogService).start()),
    provideAppInitializer(() => rememberRustGridChoice()),
  ],
};
