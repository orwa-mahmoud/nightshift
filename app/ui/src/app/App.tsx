import "@mantine/core/styles.css";
import "@core/global.css";
import "@core/i18n-types";
import { i18n } from "@core/i18n";
import { theme } from "@core/theme";
import { MantineProvider } from "@mantine/core";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Suspense } from "react";
import { I18nextProvider } from "react-i18next";
import { RouterProvider } from "react-router";
import { ErrorBoundary } from "./errors/ErrorBoundary";
import { PageFailed } from "./errors/PageFailed";
import { FocusModeProvider } from "./frame/focus-mode";
import { LiveUpdates } from "./LiveUpdates";
import { Preferences } from "./Preferences";
import { router } from "./router";
import { catalog } from "./catalog";
import { CatalogProvider } from "@shared/catalog/context";
import { ChatPanelProvider } from "@shared/chat/panel";

const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } } });

const reloadPage = (): void => {
  window.location.reload();
};

/** The whole app failed to draw: the only way back is a fresh page. */
const appFailed = () => <PageFailed onRetry={reloadPage} />;

export const App = () => (
  <I18nextProvider i18n={i18n}>
    <MantineProvider theme={theme} defaultColorScheme="auto">
      <QueryClientProvider client={queryClient}>
        <ErrorBoundary where="app" fallback={appFailed}>
          <Suspense fallback={null}>
            <Preferences>
              <CatalogProvider catalog={catalog}>
                <FocusModeProvider>
                  <ChatPanelProvider>
                    <LiveUpdates />
                    <RouterProvider router={router} />
                  </ChatPanelProvider>
                </FocusModeProvider>
              </CatalogProvider>
            </Preferences>
          </Suspense>
        </ErrorBoundary>
      </QueryClientProvider>
    </MantineProvider>
  </I18nextProvider>
);
