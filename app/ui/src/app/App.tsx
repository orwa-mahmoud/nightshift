import "@mantine/core/styles.css";
import "@core/global.css";
import "@core/i18n-types";
import { i18n } from "@core/i18n";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Suspense } from "react";
import { I18nextProvider } from "react-i18next";
import { RouterProvider } from "react-router";
import { AppTheme } from "./AppTheme";
import { ErrorBoundary } from "./errors/ErrorBoundary";
import { PageFailed } from "./errors/PageFailed";
import { LiveUpdates } from "./LiveUpdates";
import { Preferences } from "./Preferences";
import { router } from "./router";
import { catalog } from "./catalog";
import { CatalogProvider } from "@shared/catalog/context";
import { ChatPanelProvider } from "@shared/chat/panel";
import { LiveCards } from "@shared/decisions/LiveCards";

const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } } });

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
                  <RouterProvider router={router} />
                </ChatPanelProvider>
              </CatalogProvider>
            </Preferences>
          </Suspense>
        </ErrorBoundary>
      </AppTheme>
    </QueryClientProvider>
  </I18nextProvider>
);
