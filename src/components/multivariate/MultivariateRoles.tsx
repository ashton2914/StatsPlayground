import { Checkbox } from "@/components/ui";
import type { MultivariateField } from "@/types/multivariate";

export function MultivariateRoles({ fields, selected, onChange, label, disabled = false, maximum = 64 }: {
  fields: readonly MultivariateField[]; selected: readonly MultivariateField[];
  onChange: (fields: MultivariateField[]) => void; label: string; disabled?: boolean; maximum?: number;
}) {
  return <fieldset className="sp-multivariate-roles"><legend>{label}</legend>
    {fields.map((field) => {
      const checked = selected.some((s) => s.columnId === field.columnId);
      return <Checkbox key={field.columnId} checked={checked} disabled={disabled || !checked && selected.length >= maximum}
        onChange={(e) => onChange(e.target.checked ? [...selected, field] : selected.filter((s) => s.columnId !== field.columnId))}>
        {field.name}
      </Checkbox>;
    })}
  </fieldset>;
}
