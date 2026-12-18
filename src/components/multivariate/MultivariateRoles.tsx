import { useTranslation } from "react-i18next";
import { Checkbox } from "@/components/ui";
import type { MultivariateField } from "@/types/multivariate";

export function MultivariateRoles({ fields, selected, onChange, label, disabled = false, maximum = 64 }: {
  fields: readonly MultivariateField[]; selected: readonly MultivariateField[];
  onChange: (fields: MultivariateField[]) => void; label: string; disabled?: boolean; maximum?: number;
}) {
  const { t } = useTranslation();
  const missing = selected.filter(s => !fields.some(f => f.columnId === s.columnId && f.name === s.name && f.type === s.type));
  return <fieldset className="sp-multivariate-roles"><legend>{label}</legend>
    {missing.map(field => <Checkbox key={`missing-${field.columnId}`} checked disabled={disabled}
      onChange={() => onChange(selected.filter(s => s !== field))}>
      {t("tableTransform.missingColumn", { column: field.name })}
    </Checkbox>)}
    {fields.map((field) => {
      const stale = missing.some(s => s.columnId === field.columnId || s.name === field.name);
      const checked = !stale && selected.some((s) => s.columnId === field.columnId);
      return <Checkbox key={field.columnId} checked={checked} disabled={disabled || stale || !checked && selected.length >= maximum}
        onChange={(e) => onChange(e.target.checked ? [...selected, field] : selected.filter((s) => s.columnId !== field.columnId))}>
        {field.name}
      </Checkbox>;
    })}
  </fieldset>;
}
