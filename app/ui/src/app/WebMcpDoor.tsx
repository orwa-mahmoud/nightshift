import { reportError } from "@shared/api/report-error";
import { useCatalog } from "@shared/catalog/context";
import { modelContextOf, WebMcpRegistration } from "@shared/catalog/webmcp";
import { useEffect } from "react";

/**
 * Registers this screen's actions as WebMCP tools when the browser has the API, so an agent in the
 * browser does what a click does. Without the API, nothing is registered and the page is unchanged.
 */
export const WebMcpDoor = () => {
  const catalog = useCatalog();
  useEffect(() => {
    const context = modelContextOf(document);
    if (context === undefined) return;
    const registration = new WebMcpRegistration(catalog, context, (error) => { reportError(error, "webmcp"); });
    return registration.start();
  }, [catalog]);
  return null;
};
