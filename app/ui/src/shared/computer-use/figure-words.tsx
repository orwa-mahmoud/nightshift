import { IconCpu, IconDatabase, IconDeviceSdCard, IconUsers } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useFormat } from "../format";
import type { ComputerSize, Measure, WorkingFigures } from "./figures";

export const MEASURE_ICONS: Readonly<Record<Measure, ReactNode>> = {
  memory: <IconDeviceSdCard size={16} />,
  processor: <IconCpu size={16} />,
  disk: <IconDatabase size={16} />,
  agents: <IconUsers size={16} />,
};

/** Cores in use to two decimals below one core, where most of a shift's waiting is, and to one above. */
const roundedCores = (cores: number): number => {
  const parts = cores < 1 ? 100 : 10;
  return Math.round(cores * parts) / parts;
};

/** The figures in words: each by its name and in the unit a person reads it in, and the ones that follow the work in one line. */
export const useFigureWords = () => {
  const { t } = useTranslation();
  const format = useFormat();
  const words: Readonly<Record<Measure, (value: number) => string>> = {
    memory: format.memory,
    processor: (value) => {
      const count = roundedCores(value);
      return t("computer.cores", { count, amount: format.number(count) });
    },
    disk: format.bytes,
    agents: format.number,
  };
  const name = (measure: Measure): string => t(`computer.measures.${measure}`);
  /** One figure; a missing one says that it could not be read. */
  const say = (measure: Measure, value: number | null): string => (value === null ? t("computer.unread") : words[measure](value));
  /** What the computer itself has of a measure, to read a figure against; null for one it has no most of, or when it is not known. */
  const ofComputer = (measure: Measure, { memory, cores }: ComputerSize): string | null => {
    const most = { memory, processor: cores, disk: null, agents: null }[measure];
    return most === null ? null : t("computer.has", { amount: words[measure](most) });
  };
  /** Such as "0.9 GB · 0.3 cores · 3 agents"; a figure that could not be read is left out, and nothing is left when none could. */
  const line = ({ memory, processor, agents }: WorkingFigures): string =>
    [
      ...(memory === null ? [] : [words.memory(memory)]),
      ...(processor === null ? [] : [words.processor(processor)]),
      ...(agents === null ? [] : [t("computer.agents", { count: agents })]),
    ].join(" · ");
  return { name, say, ofComputer, line };
};
