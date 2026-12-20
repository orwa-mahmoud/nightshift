import { projectShiftPath } from "@shared/project-tabs";
import { Navigate, useLocation, useParams } from "react-router";

/** Sends a saved link with a shift's earlier address to the same page of the same shift, with the section and the record it names. */
export const FormerAddress = () => {
  const { projectId = "", shiftId = "", "*": rest = "" } = useParams();
  const { search, hash } = useLocation();
  const path = projectShiftPath(projectId, shiftId);
  const pathname = rest === "" ? path : `${path}/${rest}`;
  return <Navigate to={{ pathname, search, hash }} replace />;
};
