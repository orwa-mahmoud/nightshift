// In a cascade layer, so the app's own styles win whichever file the browser loads last.
import "@mantine/core/styles.layer.css";
import "@core/global.css";
import "@core/print.css";
import "@core/i18n-types";
import { i18n } from "@core/i18n";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Suspense } from "react";
import { I18nextProvider } from "react-i18next";
import { RouterProvider } from "react-router";
import { AppTheme } from "./AppTheme";
import { ErrorBoundary } from "./errors/ErrorBoundary";
import { PageFailed } from "./errors/PageFailed";
import { ConnectionNotice } from "./ConnectionNotice";
import { UnsignedNotice } from "./UnsignedNotice";
import { LiveUpdates } from "./LiveUpdates";
import { Preferences } from "./Preferences";
import { isAppPage, router } from "./router";
import { ShiftTarget } from "./ShiftTarget";
import { catalog } from "./catalog";
import { ApiError, NETWORK_ERROR } from "@shared/api/client";
import { AppPagesContext } from "@shared/app-pages";
import { ShiftTargetProvider } from "@shared/approval/shift-target";
import { CatalogProvider } from "@shared/catalog/context";
import { ChatPanelProvider } from "@shared/chat/panel";
import { AlertNotices } from "@features/control-room/alerts/AlertNotices";
import { LiveCards } from "@shared/decisions/LiveCards";
import { RecordFileProvider } from "@shared/records/RecordFileWindow";

/** How often a read that never reached the server is asked again, and how long after. An answer, whatever it says, stands. */
const LOST_READ = { times: 3, waitMs: 1000 } as const;

const queryClient = new QueryClient({
  defaultOptions: {
    // The app's own server answers, whether or not the browser has the internet: nothing waits for it to come back.
    mutations: { networkMode: "always" },
    queries: {
      networkMode: "always",
      refetchOnReconnect: true,
      retry: (failures, error) => failures < LOST_READ.times && error instanceof ApiError && error.code === NETWORK_ERROR,
      retryDelay: LOST_READ.waitMs,
      refetchOnWindowFocus: false,
    },
  },
});

const reloadPage = (): void => {
  window.location.reload();
};

/** The whole app failed to draw: the only way back is a fresh page. */
const appFailed = () => <PageFailed onRetry={reloadPage} />;

export const App = () => (
  <I18nextProvider i18n={i18n}>
    <QueryClientProvider client={queryClient}>
      <AppTheme>
        <ErrorBoundary where="app" fallback={appFailed}>
          <Suspense fallback={null}>
            <Preferences>
              <CatalogProvider catalog={catalog}>
                <ChatPanelProvider>
                  <LiveUpdates />
                  <LiveCards />
                  <AlertNotices />
                  <ShiftTargetProvider value={ShiftTarget}>
                    <AppPagesContext value={isAppPage}>
                      <RecordFileProvider>
                        <RouterProvider router={router} />
                      </RecordFileProvider>
                    </AppPagesContext>
                  </ShiftTargetProvider>
                  <ConnectionNotice />
                  <UnsignedNotice />
                </ChatPanelProvider>
              </CatalogProvider>
            </Preferences>
          </Suspense>
        </ErrorBoundary>
      </AppTheme>
    </QueryClientProvider>
  </I18nextProvider>
);
