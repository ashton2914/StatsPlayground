import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { AnalysisFrame } from "./AnalysisFrame";

export function AnalysisMethods({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  return (
    <AnalysisFrame title={t("analysis.methodsAndAssumptions")} defaultExpanded={false} data-analysis-block="methods">
      {children}
    </AnalysisFrame>
  );
}
