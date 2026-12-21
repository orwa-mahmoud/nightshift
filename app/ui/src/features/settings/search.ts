import { createContext, useContext } from "react";

/** What a person searches the settings for; empty shows them all. */
export const SettingSearch = createContext("");

/** Whether a setting is one the search looks for: each word of it is in the setting's own words. */
export const useFound = (...words: readonly string[]): boolean => {
  const wanted = useContext(SettingSearch).trim().toLocaleLowerCase();
  if (wanted === "") return true;
  const said = words.join(" ").toLocaleLowerCase();
  return wanted.split(/\s+/).every((word) => said.includes(word));
};
