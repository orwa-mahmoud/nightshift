import { fromHome, HOME } from "@core/home";
import type { ClipboardEvent } from "react";
import { useHome } from "./use-projects";

/** How a path is shown to a person: with their home folder as `~`, and whole on hover and in what is copied from it. */
export const useShownPath = (path: string) => {
  const home = useHome();
  const shown = fromHome(path, home);
  const onCopy = (event: ClipboardEvent<HTMLElement>) => {
    const picked = window.getSelection()?.toString() ?? "";
    if (home === null || shown === path || picked === "" || !shown.startsWith(picked)) return;
    event.preventDefault();
    event.clipboardData.setData("text/plain", `${home}${picked.slice(HOME.length)}`);
  };
  return { shown, whole: { title: path, onCopy } };
};
