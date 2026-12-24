import type { ComponentType } from "react";
import { useParams } from "react-router";

/**
 * A page about the one thing its address names, such as a plan or a council. Going straight from one to
 * another starts the page afresh: what is typed, picked or open on it belongs to the one it was opened for.
 */
export const freshPage = (Page: ComponentType): ComponentType => {
  const FreshPage = () => <Page key={Object.values(useParams()).join("/")} />;
  return FreshPage;
};
