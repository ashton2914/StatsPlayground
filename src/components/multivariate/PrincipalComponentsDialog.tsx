import { useTranslation } from "react-i18next";
import { NumberField, Select } from "@/components/ui";
import { createPrincipalComponentsDefinition, isPrincipalComponentsDefinition, type PrincipalComponentsDefinition } from "@/types/principalComponents";
import { NumericDialog, type NumericDialogProps } from "./CorrelationDialog";

export function PrincipalComponentsDialog(props: NumericDialogProps<PrincipalComponentsDefinition>) {
  const { t } = useTranslation();
  return <NumericDialog {...props} title={t("multivariate.pca.title")} invalid={t("multivariate.pca.invalid")}
    runLabel={t("multivariate.pca.run")}
    worksheetSummary={d => t("multivariate.pca.scope", { variables: d.variables.length, rows: props.dataset.rowCount })}
    create={createPrincipalComponentsDefinition} validate={isPrincipalComponentsDefinition}>
    {(d, set, disabled) => <>
      <Select label={t("multivariate.pca.basis")} value={d.basis} disabled={disabled}
        onChange={e => set({ ...d, basis: e.target.value === "covariance" ? "covariance" : "correlation" })}>
        <option value="correlation">{t("multivariate.pca.correlation")}</option>
        <option value="covariance">{t("multivariate.pca.covariance")}</option>
      </Select>
      <Select label={t("multivariate.pca.retention")} value={d.retention.type} disabled={disabled}
        onChange={e => set({ ...d, retention: e.target.value === "count" ? { type: "count", count: 2 } : { type: "cumulativeVariance", percent: 95 } })}>
        <option value="cumulativeVariance">{t("multivariate.pca.target")}</option>
        <option value="count">{t("multivariate.pca.count")}</option>
      </Select>
      {d.retention.type === "count"
        ? <NumberField label={t("multivariate.pca.count")} value={d.retention.count || ""} min={1} max={d.variables.length} step={1} disabled={disabled}
          onValueChange={v => set({ ...d, retention: { type: "count", count: v ?? 0 } })} />
        : <NumberField label={t("multivariate.pca.target")} value={d.retention.percent || ""} min={0} max={100} step="any" disabled={disabled}
          onValueChange={v => set({ ...d, retention: { type: "cumulativeVariance", percent: v ?? 0 } })} />}
    </>}
  </NumericDialog>;
}
