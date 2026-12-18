import { useTranslation } from "react-i18next";

import { MenuSubmenu } from "@/components/ui/MenuBar";

export function MultivariateMenu({ disabled, onCorrelation, onPrincipalComponents, onPartialLeastSquares, onDiscriminant, onFactorAnalysis }: {
  onFactorAnalysis: () => void;
  onDiscriminant: () => void;
  onPartialLeastSquares: () => void;
  disabled: boolean; onCorrelation: () => void; onPrincipalComponents: () => void;
}) {
  const { t } = useTranslation();
  return <MenuSubmenu label={t("multivariate.title")} disabled={disabled}>
    <button type="button" className="menu-item" role="menuitem" disabled={disabled} onClick={onCorrelation}>
      {t("multivariate.correlation.title")}
    </button>
    <button type="button" className="menu-item" role="menuitem" disabled={disabled} onClick={onPrincipalComponents}>
      {t("multivariate.pca.title")}
    </button>
    <button type="button" className="menu-item" role="menuitem" disabled={disabled} onClick={onPartialLeastSquares}>
      {t("multivariate.pls.title")}
    </button>
    <button type="button" className="menu-item" role="menuitem" disabled={disabled} onClick={onDiscriminant}>
      {t("multivariate.discriminant.title")}
    </button>
    <button type="button" className="menu-item" role="menuitem" disabled={disabled} onClick={onFactorAnalysis}>
      {t("multivariate.factor.title")}
    </button>
  </MenuSubmenu>;
}
