import { useEffect, useState } from "react";

import { ProcessCapabilityDialog } from "../src/components/processCapability/ProcessCapabilityDialog";
import { buildDistributionFieldInfo } from "../src/components/tablePropertyManagerRequest";
import type { DistributionItem } from "../src/types/distribution";
import i18n from "../src/i18n";
import "../src/index.css";

export function ProcessCapabilityHarness({ specs = { lsl: 8, usl: 12 }, fail = false, locale = "en", dark = false, initialItem }: {
  specs?: Partial<Record<"lsl" | "target" | "usl", number>>; fail?: boolean; locale?: string; dark?: boolean;
  initialItem?: DistributionItem;
}) {
  const [ready, setReady] = useState(false);
  const [submitted, setSubmitted] = useState("");
  const [manage, setManage] = useState(false);
  const [initial, setInitial] = useState<DistributionItem | undefined>(initialItem);
  const [limits, setLimits] = useState(specs);
  useEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    void i18n.changeLanguage(locale).then(() => setReady(true));
  }, [locale, dark]);
  const columns = buildDistributionFieldInfo([["Measurement","DOUBLE"],["Other","DOUBLE"],["Group","VARCHAR"],["Batch","VARCHAR"],
    ["Subgroup","BIGINT"],["Numeric batch","DOUBLE"]],
    [{ colIndex: 0, extras: { spec: limits } }, { colIndex: 1, extras: { spec: { usl: 20 } } }]);
  if (!ready) return null;
  return <div>
    {!submitted && !manage && <ProcessCapabilityDialog datasetId="fixture" defaultName="Capability study" columns={columns} initialItem={initial}
      onCancel={() => setSubmitted("cancelled")}
      onSubmit={async(item) => { if(fail)throw new Error("Cannot save this project"); setSubmitted(JSON.stringify(item)); }}
      onManageSpecifications={(item) => { setInitial(item); setManage(true); }} />}
    {manage && <button type="button" onClick={() => { setLimits({ usl: 15 }); setManage(false); }}>Save column limits and resume</button>}
    <output aria-label="Submitted study">{submitted}</output>
  </div>;
}
