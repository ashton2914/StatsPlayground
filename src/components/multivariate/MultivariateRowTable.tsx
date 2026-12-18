import { useState } from "react";
import { useTranslation } from "react-i18next";

import { AnalysisButton, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import type { AnalysisTableColumn, AnalysisTableRow } from "@/components/analysis/presentation/AnalysisTable";

export function MultivariateRowTable({ title, columns, rows }: {
  title: string; columns: AnalysisTableColumn[]; rows: AnalysisTableRow[];
}) {
  const { t } = useTranslation();
  const [offset, setOffset] = useState(0);
  const start = Math.min(offset, Math.max(0, Math.ceil(rows.length / 50) - 1) * 50);
  return <AnalysisStack>
    <AnalysisTable title={title} ariaLabel={title} columns={columns} rows={rows.slice(start, start + 50)} width="wide" />
    {rows.length > 50 && <div>
      <AnalysisText>{t("multivariate.page", { first: start + 1, last: Math.min(start + 50, rows.length), total: rows.length })}</AnalysisText>
      <AnalysisButton disabled={start === 0} onClick={() => setOffset(start - 50)}>{t("multivariate.previous")}</AnalysisButton>
      <AnalysisButton disabled={start + 50 >= rows.length} onClick={() => setOffset(start + 50)}>{t("multivariate.next")}</AnalysisButton>
    </div>}
  </AnalysisStack>;
}
