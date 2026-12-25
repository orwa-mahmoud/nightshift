import { SETTINGS_GROUP_PARAM, SETTINGS_PROJECT_PARAM } from "@shared/more-pages";
import { PROJECT_TAB_PARAM, SHIFT_SECTION_PARAM } from "@shared/project-tabs";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { GONE_WITH, wouldLoseWords } from "@shared/ui/held-words";
import { useTranslation } from "react-i18next";
import { type BlockerFunction, type Location, NavigationType, useBlocker } from "react-router";

/** The names in an address that say which part of a page shows. */
const PARTS = [PROJECT_TAB_PARAM, SETTINGS_GROUP_PARAM, SETTINGS_PROJECT_PARAM, SHIFT_SECTION_PARAM];

const showsAnotherPart = (from: Location, to: Location): boolean => {
  const [before, after] = [new URLSearchParams(from.search), new URLSearchParams(to.search)];
  return PARTS.some((part) => before.get(part) !== after.get(part));
};

/** Whether a move takes words away. An address the app puts right by itself, on another path, asks nothing. */
const losesWords: BlockerFunction = ({ currentLocation, nextLocation, historyAction }) => {
  if (currentLocation.pathname !== nextLocation.pathname) return historyAction !== NavigationType.Replace && wouldLoseWords(GONE_WITH.page);
  // Back also closes what the address held open.
  return (historyAction === NavigationType.Pop || showsAnotherPart(currentLocation, nextLocation)) && wouldLoseWords(GONE_WITH.part);
};

/** Asks before Back, a link or an agent takes away a form that holds words not saved. */
export const LeaveQuestion = () => {
  const { t } = useTranslation();
  const move = useBlocker(losesWords);
  if (move.state !== "blocked") return null;
  return <ConfirmDialog opened title={t("unsaved.title")} body={t("unsaved.body")} action={t("unsaved.action")} onClose={(isYes) => { if (isYes !== true) move.reset(); }} onConfirm={move.proceed} />;
};
