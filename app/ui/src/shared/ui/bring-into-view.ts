/** The ref of a notice a person must not miss: the page goes to it as it appears, wherever they pressed. */
export const bringIntoView = (notice: HTMLElement | null): void => { notice?.scrollIntoView({ block: "center" }); };
