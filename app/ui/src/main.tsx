import { App } from "@app/App";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

const root = document.getElementById("root");
if (root === null) throw new Error("the page has no #root element to render the app into");

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
