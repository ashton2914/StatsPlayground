import { useTranslation } from "react-i18next";
import { NumberField, Select } from "@/components/ui";
import { createFactorAnalysisDefinition, isFactorAnalysisDefinition, type FactorAnalysisDefinition } from "@/types/factorAnalysis";
import { NumericDialog, type NumericDialogProps } from "./CorrelationDialog";

export function FactorAnalysisDialog(props: NumericDialogProps<FactorAnalysisDefinition>) {
  const { t } = useTranslation();
  const label = (key: string) => t(`multivariate.factor.${key}`);
  return <NumericDialog {...props} initialColumnCount={3} title={label("title")} invalid={label("invalid")}
    create={createFactorAnalysisDefinition} validate={isFactorAnalysisDefinition}>
    {(d,set,disabled) => <>
      <Select label={label("extraction")} disabled={disabled} value={d.extraction}
        onChange={e => set({ ...d, extraction: e.target.value === "principalAxis" ? "principalAxis" : "maximumLikelihood" })}>
        <option value="maximumLikelihood">{label("maximumLikelihood")}</option>
        <option value="principalAxis">{label("principalAxis")}</option>
      </Select>
      <NumberField label={label("count")} value={d.factorCount || ""} min={1} step={1} disabled={disabled}
        onValueChange={value => set({ ...d, factorCount: value ?? 0 })} />
      <Select label={label("rotation")} disabled={disabled} value={d.rotation}
        onChange={e => set({ ...d, rotation: e.target.value === "none" ? "none" : "varimax" })}>
        <option value="varimax">{label("varimax")}</option>
        <option value="none">{label("none")}</option>
      </Select>
    </>}
  </NumericDialog>;
}
