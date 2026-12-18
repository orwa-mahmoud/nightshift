import { reportError } from "@shared/api/report-error";
import { useEffect } from "react";
import { useLocation, useRouteError } from "react-router";
import { PageFailed } from "./PageFailed";

/** A route that failed to load or render outside a page's own boundary. */
export const RouteError = () => {
  const error = useRouteError();
  const location = useLocation();
  useEffect(() => { reportError(error, location.pathname); }, [error, location.pathname]);
  return <PageFailed onRetry={() => { window.location.reload(); }} />;
};
