import type { RouteObject } from "react-router";
import { ATTESTATION_PAGE_PATHS } from "./paths";

export const attestationRoutes: RouteObject[] = [
  { path: ATTESTATION_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./AttestationPage")).AttestationPage }) },
];
