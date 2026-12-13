import type { NavEntry } from "@shared/nav";
import { IconSignature } from "@tabler/icons-react";
import { ATTESTATION_PAGE_PATHS } from "./paths";

export const attestationNav: NavEntry = { id: "attestation", path: ATTESTATION_PAGE_PATHS.all, icon: IconSignature, labelKey: "attestation" };
