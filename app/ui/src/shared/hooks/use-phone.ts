import { LAYOUT } from "@core/constants";
import { useMediaQuery } from "@mantine/hooks";

/** Whether the window is as narrow as a phone's. */
export const usePhone = (): boolean => useMediaQuery(`(max-width: ${String(LAYOUT.phoneMaxWidth)}px)`);
