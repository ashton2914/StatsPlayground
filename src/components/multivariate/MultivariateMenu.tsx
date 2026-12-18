import { useTranslation } from "react-i18next";

import { MenuSubmenu } from "@/components/ui/MenuBar";

export function MultivariateMenu({ disabled, onCorrelation }: { disabled: boolean; onCorrelation: () => void }) {
  const { t } = useTranslation();
  return <MenuSubmenu label={t("multivariate.title")} disabled={disabled}>
    <button type="button" className="menu-item" role="menuitem" disabled={disabled} onClick={onCorrelation}>
      {t("multivariate.correlation.title")}
    </button>
  </MenuSubmenu>;
}
