import { useTranslation } from "react-i18next";

import { CONTROL_CHART_TYPES } from "@/types/controlChart";
import type { ControlChartType } from "@/types/controlChart";
import { MenuSubmenu } from "./ui/MenuBar";

export function QualityEngineeringMenu({ disabled, onControlChart, onPareto, onOcCurve, onScreening, onCapability, onGaugeStudy, onMsa }: {
  disabled: boolean;
  onControlChart: (type: ControlChartType) => void;
  onPareto: () => void;
  onOcCurve: () => void;
  onScreening: () => void;
  onCapability: () => void;
  onGaugeStudy: () => void;
  onMsa: () => void;
}) {
  const { t } = useTranslation();
  return <MenuSubmenu label={t("msa.qualityAndProcess")}>
    <MenuSubmenu label={t("controlChart.title")} disabled={disabled}>
      {CONTROL_CHART_TYPES.map((type) => <button key={type} type="button" role="menuitem"
        className="menu-item" disabled={disabled} onClick={() => onControlChart(type)}>{t(`controlChart.types.${type}`)}</button>)}
    </MenuSubmenu>
    <button type="button" role="menuitem" className="menu-item" disabled={disabled} onClick={onPareto}>{t("pareto.title")}</button>
    <button type="button" role="menuitem" className="menu-item" disabled={disabled} onClick={onOcCurve}>{t("ocCurve.title")}</button>
    <button type="button" role="menuitem" className="menu-item" disabled={disabled} onClick={onScreening}>{t("processScreening.title")}</button>
    <button type="button" role="menuitem" className="menu-item" disabled={disabled} onClick={onCapability}>{t("processCapability.title")}</button>
    <button type="button" role="menuitem" className="menu-item" disabled={disabled} onClick={onGaugeStudy}>{t("msa.variabilityGaugeTitle")}</button>
    <button type="button" role="menuitem" className="menu-item" disabled={disabled} onClick={onMsa}>{t("msa.title")}</button>
  </MenuSubmenu>;
}
