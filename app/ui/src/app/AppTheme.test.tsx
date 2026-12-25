import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { stubFetch } from "../../test/fetch-stub";
import { AppTheme } from "./AppTheme";

const SCHEME = "data-mantine-color-scheme";

afterEach(() => { vi.unstubAllGlobals(); });

it("prints a page kept in dark colours in the light ones, and gives the screen its own back", async () => {
  stubFetch(() => new Response(null, { status: 404 }));
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AppTheme>
        <p>A receipt</p>
      </AppTheme>
    </QueryClientProvider>,
  );
  await screen.findByText("A receipt");
  const root = document.documentElement;
  root.setAttribute(SCHEME, "dark");
  fireEvent(window, new Event("beforeprint"));
  fireEvent(window, new Event("beforeprint"));
  expect(root).toHaveAttribute(SCHEME, "light");
  fireEvent(window, new Event("afterprint"));
  expect(root).toHaveAttribute(SCHEME, "dark");
});
