import { useState } from "react";
import { MultivariateMenu } from "@/components/multivariate/MultivariateMenu";
import { MenuBar, MenuDropdown } from "@/components/ui/MenuBar";
import "@/i18n";
import "@/index.css";
import "@/App.css";

export function MultivariateMenuHarness({ disabled = false }: { disabled?: boolean }) {
  const [action, setAction] = useState("");
  return <div><MenuBar><MenuDropdown label="Analyze">
    <MultivariateMenu disabled={disabled} onCorrelation={() => setAction("multivariateCorrelation")}
      onPartialLeastSquares={() => setAction("partialLeastSquares")}
      onFactorAnalysis={() => setAction("factorAnalysis")}
      onDiscriminant={() => setAction("discriminant")}
      onPrincipalComponents={() => setAction("principalComponents")} />
  </MenuDropdown></MenuBar><output>{action}</output></div>;
}
