import { SETTINGS_GROUP_PARAM, SETTINGS_PATH } from "@shared/more-pages";

/** The group of Settings that holds the profiles: the one place they are made and changed. */
export const PROFILES_GROUP = "profiles";
/** Names the profile that group goes to when it opens. */
export const PROFILE_PARAM = "profile";

/** The link to the profiles in Settings, at one of them when its key is given. */
export const profilePath = (key: string | null = null): string =>
  `${SETTINGS_PATH}?${new URLSearchParams({ [SETTINGS_GROUP_PARAM]: PROFILES_GROUP, ...(key === null ? {} : { [PROFILE_PARAM]: key }) }).toString()}`;
