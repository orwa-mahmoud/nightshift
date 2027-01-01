import type { ControlProgram } from "@contracts/control-room";
import { NAMESPACES } from "@core/constants";
import { Table, Text } from "@mantine/core";
import { useFigureWords } from "@shared/computer-use/figure-words";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { useLiveWords } from "./words";

/** The largest programs no agent started, to look at only: a wrong click could lose unsaved work, so none of them can be stopped. */
export const OtherPrograms = ({ programs }: Readonly<{ programs: readonly ControlProgram[] }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { name } = useFigureWords();
  const { say } = useLiveWords();
  return (
    <Section title={t("others.title")}>
      <Text size="sm" c="dimmed">
        {t("others.about")}
      </Text>
      <Table verticalSpacing={6} horizontalSpacing="xs" data-testid="other-programs">
        <Table.Thead>
          <Table.Tr>
            <Table.Th>{t("others.program")}</Table.Th>
            <Table.Th ta="end">{name("memory")}</Table.Th>
            <Table.Th ta="end">{name("processor")}</Table.Th>
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {programs.map((program) => (
            <Table.Tr key={`${program.name} ${String(program.isKnown)}`}>
              <Table.Td style={{ overflowWrap: "anywhere" }}>
                <Text size="sm" dir="auto">
                  {program.name}
                </Text>
                <Text size="xs" c="dimmed">
                  {[...(program.processes > 1 ? [t("processes", { count: program.processes })] : []), ...(program.isKnown ? [] : [t("others.unknown")])].join(" · ")}
                </Text>
              </Table.Td>
              <Table.Td ta="end" style={{ fontVariantNumeric: "tabular-nums" }}>{say("memory", program.memory)}</Table.Td>
              <Table.Td ta="end" style={{ fontVariantNumeric: "tabular-nums" }}>{say("processor", program.processor)}</Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
    </Section>
  );
};
