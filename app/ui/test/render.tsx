import "@core/i18n-types";
import { i18n } from "@core/i18n";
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

const theme = themeWith(DEFAULT_APPEARANCE, i18n.t("actions.close"));

/** Renders inside the same providers the app uses, with a fresh query cache. */
export const renderWithProviders = (
  ui: ReactNode,
  options: { readonly dir?: "ltr" | "rtl"; readonly catalog?: ActionCatalog } = {},
) => {
  const catalog = options.catalog ?? new ActionCatalog();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <I18nextProvider i18n={i18n}>
      <MantineProvider theme={theme} env="test">
        <DirectionProvider initialDirection={options.dir ?? "ltr"} detectDirection={false}>
          <QueryClientProvider client={client}>
            <CatalogProvider catalog={catalog}>
              <ChatPanelProvider>
                <Suspense fallback={null}>{ui}</Suspense>
              </ChatPanelProvider>
            </CatalogProvider>
          </QueryClientProvider>
        </DirectionProvider>
      </MantineProvider>
    </I18nextProvider>,
  );
};
