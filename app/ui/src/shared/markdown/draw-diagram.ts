import type { MantineTheme } from "@mantine/core";
import type { MermaidConfig } from "mermaid";

/** What the browser itself draws text in: the picture stands apart from the page, so the page's own fonts do not reach it. */
const FONT = 'system-ui, -apple-system, "Segoe UI", sans-serif';

/** The app's colours for a diagram, on a light or a dark page. */
const lookOf = ({ colors, primaryColor, white, black }: MantineTheme, dark: boolean): NonNullable<MermaidConfig["themeVariables"]> => {
  const accent = colors[primaryColor] ?? colors.blue;
  const [text, line, sheet, edge] = dark ? [colors.dark[0], colors.dark[2], colors.dark[7], colors.dark[4]] : [black, colors.gray[6], colors.gray[0], colors.gray[4]];
  return {
    darkMode: dark,
    fontFamily: FONT,
    background: dark ? colors.dark[6] : white,
    primaryColor: dark ? colors.dark[5] : accent[0],
    primaryBorderColor: accent[5],
    primaryTextColor: text,
    secondaryColor: sheet,
    tertiaryColor: sheet,
    lineColor: line,
    textColor: text,
    clusterBkg: sheet,
    clusterBorder: edge,
    edgeLabelBackground: dark ? colors.dark[6] : white,
  };
};

export interface DrawnDiagram {
  readonly src: string;
  readonly width: number;
}

/** A dashed, plain or thick arrow written with an empty label, `-. .->`, which means the arrow without one. */
const EMPTY_LABELS: readonly (readonly [RegExp, string])[] = [
  [/-\.\s+\.->/g, "-.->"],
  [/--\s+-->/g, "-->"],
  [/==\s+==>/g, "==>"],
];

const withoutEmptyLabels = (text: string): string => EMPTY_LABELS.reduce((said, [written, meant]) => said.replace(written, meant), text);

let drawn = 0;

/** Draw a Mermaid diagram as an image. The library is fetched the first time a page holds one. */
export const drawDiagram = async (text: string, theme: MantineTheme, dark: boolean): Promise<DrawnDiagram> => {
  const { default: mermaid } = await import("mermaid");
  mermaid.initialize({ startOnLoad: false, securityLevel: "strict", suppressErrorRendering: true, fontFamily: FONT, theme: "base", themeVariables: lookOf(theme, dark) });
  drawn += 1;
  const id = `diagram-${String(drawn)}`;
  const { svg, width, height } = await mermaid.render(id, text).catch((error: unknown) => {
    const meant = withoutEmptyLabels(text);
    if (meant === text) throw error;
    return mermaid.render(id, meant);
  });
  // An image takes its size from the picture itself, so it is written there.
  const root = new DOMParser().parseFromString(svg, "image/svg+xml").documentElement;
  root.setAttribute("width", String(width));
  root.setAttribute("height", String(height));
  return { src: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(root))}`, width };
};
