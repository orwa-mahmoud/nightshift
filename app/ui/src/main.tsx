import { App } from "@app/App";
import { signIn } from "@shared/api/session";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

/** When this tab last started over for an update, so a file that stays missing never reloads it in a loop. */
const UPDATED_AT = "nightshift:updated-at";
const UPDATE_PAUSE_MS = 10_000;

// A tab open since before the app was updated asks for files that are gone. It starts over on the new version.
window.addEventListener("vite:preloadError", (event) => {
  const last = Number(sessionStorage.getItem(UPDATED_AT) ?? 0);
  if (Date.now() - last < UPDATE_PAUSE_MS) return;
  sessionStorage.setItem(UPDATED_AT, String(Date.now()));
  event.preventDefault();
  window.location.reload();
});

const root = document.getElementById("root");
if (root === null) throw new Error("the page has no #root element to render the app into");

// A browser that comes with a link signs in first, so no screen asks before it may. One that cannot is told by what it asks next.
await signIn().catch((error: unknown) => { console.error("signing this browser in failed", error); });
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
