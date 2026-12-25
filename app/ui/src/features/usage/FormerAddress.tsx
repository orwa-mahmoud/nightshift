import { Navigate, useLocation } from "react-router";
import { USAGE_PAGE_PATHS } from "./paths";

/** Sends a saved link to the usage page's earlier address to the same page, with the filter and the view it names. */
export const FormerAddress = () => {
  const { search, hash } = useLocation();
  return <Navigate to={{ pathname: USAGE_PAGE_PATHS.all, search, hash }} replace />;
};
