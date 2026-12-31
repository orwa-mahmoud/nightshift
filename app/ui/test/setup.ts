import "@testing-library/jest-dom/vitest";
import { cleanup, configure } from "@testing-library/react";
import { afterEach } from "vitest";

// jsdom has no layout engine; Mantine reads these.
Object.defineProperty(window, "matchMedia", {
  writable: true,
  value: (query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener: () => undefined,
    removeListener: () => undefined,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    dispatchEvent: () => false,
  }),
});

class NoopResizeObserver {
  readonly observe = (): void => undefined;
  readonly unobserve = (): void => undefined;
  readonly disconnect = (): void => undefined;
}
window.ResizeObserver = NoopResizeObserver;
Element.prototype.scrollIntoView = () => undefined;
// jsdom has no pointer capture; an element that takes the pointer on press does so in a browser.
Element.prototype.setPointerCapture = () => undefined;
Element.prototype.releasePointerCapture = () => undefined;
Element.prototype.hasPointerCapture = () => false;
// jsdom has no font loading; Mantine's growing text areas listen for it.
Object.defineProperty(document, "fonts", { configurable: true, value: new EventTarget() });

// A browser keeps what a person chose, a tab its session storage, and the address a list's filters; each test is a browser of its own.
afterEach(() => {
  cleanup();
  sessionStorage.clear();
  localStorage.clear();
  window.history.replaceState(null, "", "/");
});

// How long a screen has to show what a test waits for. A page's first render imports its whole
// module graph, which takes seconds when every test file runs at once; the test's own time limit
// (vitest's testTimeout) stays the bound on a test that never gets there.
configure({ asyncUtilTimeout: 5000 });

/** jsdom has no EventSource; screens under test open the live stream and get a quiet one. */
class QuietEventSource extends EventTarget {
  readonly url: string;
  readonly withCredentials: boolean;
  readyState = 1;
  constructor(url: string | URL, init?: EventSourceInit) {
    super();
    this.url = String(url);
    this.withCredentials = init?.withCredentials ?? false;
  }
  close(): void {
    this.readyState = 2;
  }
}
Object.defineProperty(window, "EventSource", { writable: true, value: QuietEventSource });
