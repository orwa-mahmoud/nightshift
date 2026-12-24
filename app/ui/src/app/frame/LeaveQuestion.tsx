import { SETTINGS_GROUP_PARAM } from "@shared/more-pages";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { isPageHoldingWords } from "@shared/ui/held-words";
import { useTranslation } from "react-i18next";
import { type BlockerFunction, type Location, NavigationType, useBlocker } from "react-router";
import { PROJECT_TAB_PARAM } from "@shared/project-tabs";

/** The parts of an address that say which part of a page shows; another one takes the forms of this one away. */
const PARTS = [PROJECT_TAB_PARAM, SETTINGS_GROUP_PARAM] as const;

const showsAnotherPart = (from: Location, to: Location): boolean => {
  const [before, after] = [new URLSearchParams(from.search), new URLSearchParams(to.search)];
  return from.pathname === to.pathname && PARTS.some((part) => before.get(part) !== after.get(part));
};

/** Whether a move takes the open form away. An address the app puts right by itself, on another path, asks nothing. */
const losesWords: BlockerFunction = ({ currentLocation, nextLocation, historyAction }) =>
  isPageHoldingWords() && (historyAction === NavigationType.Pop || showsAnotherPart(currentLocation, nextLocation) || (historyAction === NavigationType.Push && currentLocation.pathname !== nextLocation.pathname));

/** Asks before Back, a link or an agent leaves a page whose form holds words that are not saved. */
export const LeaveQuestion = () => {
  const { t } = useTranslation();
  const move = useBlocker(losesWords);
  if (move.state !== "blocked") return null;
  return <ConfirmDialog opened title={t("unsaved.title")} body={t("unsaved.body")} action={t("unsaved.action")} onClose={(isYes) => { if (isYes !== true) move.reset(); }} onConfirm={move.proceed} />;
};
