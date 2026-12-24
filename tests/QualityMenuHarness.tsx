import { useEffect, useState } from "react";

import { QualityEngineeringMenu } from "@/components/QualityEngineeringMenu";
import { ControlChartDialog } from "@/components/controlChart/ControlChartDialog";
import { MenuBar, MenuDropdown } from "@/components/ui/MenuBar";
import i18n from "@/i18n";
import { dataService } from "@/services/dataService";
import type { ControlChartType } from "@/types/controlChart";
import type { DatasetMeta } from "@/types/data";
import "@/index.css";
import "@/App.css";

const dataset: DatasetMeta = {
  id: "synthetic-menu", name: "Synthetic menu fixture", sourcePath: null, sourceType: "manual",
  rowCount: 3, colCount: 3, generation: 0, createdAt: "now", updatedAt: "now",
};

export function QualityMenuHarness({ disabled = false, locale = "en", dark = false, right = false, bottom = false }: {
  disabled?: boolean; locale?: string; dark?: boolean; right?: boolean; bottom?: boolean;
}) {
  const [ready, setReady] = useState(false);
  const [chartType, setChartType] = useState<ControlChartType | null>(null);
  const [action, setAction] = useState("");
  useEffect(() => {
    const oldColumns = dataService.getColumns, oldProps = dataService.getColumnDisplayProps;
    dataService.getColumns = async () => [["Measurement", "DOUBLE"], ["Group", "VARCHAR"], ["Order", "DOUBLE"]];
    dataService.getColumnDisplayProps = async () => [];
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    void i18n.changeLanguage(locale).then(() => setReady(true));
    return () => { dataService.getColumns = oldColumns; dataService.getColumnDisplayProps = oldProps; };
  }, [locale, dark]);
  if (!ready) return null;
  return <div>
    <div style={{ position: "fixed", ...(right ? { right: 8 } : { left: 8 }), ...(bottom ? { bottom: 8 } : { top: 8 }) }}>
      <MenuBar>
        <MenuDropdown label="Analyze">
          <QualityEngineeringMenu disabled={disabled} onControlChart={setChartType}
            onPareto={() => setAction("pareto")} onScreening={() => setAction("screening")}
            onOcCurve={() => setAction("ocCurve")}
            onCapability={() => setAction("capability")} onGaugeStudy={() => setAction("gauge")}
            onMsa={() => setAction("msa")} />
          <div className="menu-item" onClick={() => setAction("legacy")}>Legacy action</div>
        </MenuDropdown>
        <MenuDropdown label="Help"><button role="menuitem" className="menu-item" onClick={() => setAction("help")}>About</button></MenuDropdown>
      </MenuBar>
    </div>
    <button style={{ position: "fixed", bottom: 8, left: "50%" }}>Outside</button>
    {chartType && <ControlChartDialog dataset={dataset} defaultName="Synthetic chart" initialChartType={chartType}
      onCancel={() => setChartType(null)} onSubmit={async () => { setAction("submitted"); setChartType(null); }} />}
    <output aria-label="Chosen action">{action}</output>
  </div>;
}
