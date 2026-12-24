import { useTranslation } from "react-i18next";
import { Checkbox, NumberField, Select } from "@/components/ui";
import { createPartialLeastSquaresDefinition, isPartialLeastSquaresDefinition, type PartialLeastSquaresDefinition,
  type ValidationDefinition } from "@/types/partialLeastSquares";
import { RoleDialog, type NumericDialogProps } from "./CorrelationDialog";
import { MultivariateRoles } from "./MultivariateRoles";

export function ValidationControls({ value, disabled, onChange }: {
  value: ValidationDefinition; disabled: boolean; onChange: (v: ValidationDefinition) => void;
}) {
  const { t } = useTranslation();
  return <>
    <Select label={t("multivariate.pls.validation")} value={value.type} disabled={disabled} onChange={e => {
      const type = e.target.value;
      if (type === "none" || type === "leaveOneOut") onChange({type});
      else if (type === "kFold") onChange({type, folds:5, seed:1729});
    }}>
      {["none","kFold","leaveOneOut"].map(type => <option key={type} value={type}>{t(`multivariate.pls.${type}`)}</option>)}
    </Select>
    {value.type === "kFold" && <>
      <NumberField label={t("multivariate.pls.folds")} min={2} max={100000} step={1} disabled={disabled} value={value.folds || ""}
        onValueChange={v => onChange({...value,folds:v ?? 0})} />
      <NumberField label={t("multivariate.pls.seed")} min={0} max={4294967295} step={1} disabled={disabled} value={value.seed < 0 ? "" : value.seed}
        onValueChange={v => onChange({...value,seed:v ?? -1})} />
    </>}
  </>;
}

export function PartialLeastSquaresDialog(props: NumericDialogProps<PartialLeastSquaresDefinition>) {
  const { t } = useTranslation();
  const label = (key: string) => t(`multivariate.pls.${key}`);
  return <RoleDialog {...props} title={label("title")} invalid={label("invalid")} create={createPartialLeastSquaresDefinition}
    validate={isPartialLeastSquaresDefinition} selected={d => [...d.predictors,...d.responses]}>
    {(d,set,disabled,fields) => <>
      {(["predictors","responses"] as const).map(role => <MultivariateRoles key={role} label={label(role)}
        fields={fields.filter(f => !d[role === "predictors" ? "responses" : "predictors"].some(other => other.columnId === f.columnId))}
        selected={d[role]} disabled={disabled} onChange={next => set({...d,[role]:next})} />)}
      {(["scaleX","scaleY"] as const).map(key => <Checkbox key={key} checked={d[key]} disabled={disabled}
        onChange={e => set({...d,[key]:e.target.checked})}>{label(key)}</Checkbox>)}
      <Select label={t("multivariate.pca.count")} value={d.components.type} disabled={disabled}
        onChange={e => set({...d,components:e.target.value === "fixed" ? {type:"fixed",count:1} : {type:"crossValidated",maxCount:d.predictors.length}})}>
        <option value="fixed">{label("fixed")}</option><option value="crossValidated">{label("crossValidated")}</option>
      </Select>
      <NumberField label={label(d.components.type === "fixed" ? "count" : "max")} min={1} max={d.predictors.length} step={1} disabled={disabled}
        value={(d.components.type === "fixed" ? d.components.count : d.components.maxCount) || ""}
        onValueChange={v => set({...d,components:d.components.type === "fixed" ? {type:"fixed",count:v ?? 0} : {type:"crossValidated",maxCount:v ?? 0}})} />
      <ValidationControls value={d.validation} disabled={disabled} onChange={validation => set({...d,validation})} />
    </>}
  </RoleDialog>;
}
