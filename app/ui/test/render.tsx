import "@core/i18n-types";
import { i18n, loadEveryArea } from "@core/i18n";
import { DEFAULT_APPEARANCE } from "@contracts/settings";
import { themeWith } from "@core/theme";
import { DirectionProvider, MantineProvider } from "@mantine/core";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import type { ReactNode } from "react";
import { Suspense } from "react";
import { I18nextProvider } from "react-i18next";
import { ActionCatalog } from "@shared/catalog/catalog";
import { CatalogProvider } from "@shared/catalog/context";
import { ChatPanelProvider } from "@shared/chat/panel";
import { RecordFileProvider } from "@shared/records/RecordFileWindow";

// The app reads every area's words once its first page stands, so a part that opens later never waits for them.
await loadEveryArea();

const theme = themeWith(DEFAULT_APPEARANCE, i18n.t("actions.close"));

/**
 * Renders inside the same providers the app uses, with a fresh query cache. Mantine's test setting draws
 * every list and menu where its field is; `asInBrowser` lets each open where it does in the app. An open
 * list then counts as hidden, since jsdom gives its field no place on the page.
 */
export const renderWithProviders = (
  ui: ReactNode,
  options: { readonly dir?: "ltr" | "rtl"; readonly catalog?: ActionCatalog; readonly asInBrowser?: boolean } = {},
) => {
  const catalog = options.catalog ?? new ActionCatalog();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <I18nextProvider i18n={i18n}>
      <MantineProvider theme={theme} env={options.asInBrowser === true ? "default" : "test"}>
        <DirectionProvider initialDirection={options.dir ?? "ltr"} detectDirection={false}>
          <QueryClientProvider client={client}>
            <CatalogProvider catalog={catalog}>
              <ChatPanelProvider>
                <RecordFileProvider>
                  <Suspense fallback={null}>{ui}</Suspense>
                </RecordFileProvider>
              </ChatPanelProvider>
            </CatalogProvider>
          </QueryClientProvider>
        </DirectionProvider>
      </MantineProvider>
    </I18nextProvider>,
  );
};
