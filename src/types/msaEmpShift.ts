export interface MsaEmpThresholdRule { enabled: boolean; threshold: number }
export interface MsaEmpWindowRule { enabled: boolean; window: number }
export interface MsaEmpWindowThresholdRule extends MsaEmpWindowRule { threshold: number }
export interface MsaEmpCountRule extends MsaEmpWindowThresholdRule { count: number }
export interface MsaEmpShiftRules {
  rule1: MsaEmpThresholdRule;
  rule2: MsaEmpWindowRule;
  rule3: MsaEmpWindowRule;
  rule4: MsaEmpWindowRule;
  rule5: MsaEmpCountRule;
  rule6: MsaEmpCountRule;
  rule7: MsaEmpWindowThresholdRule;
  rule8: MsaEmpWindowThresholdRule;
}
export type MsaEmpShiftAxis = "meanShift" | "shiftedPartSd" | "biasSd" | "repeatabilitySd" | "inControlPartSd";
export interface MsaEmpShiftSettings {
  schemaVersion: 1;
  meanShift: number;
  shiftedPartSd: number;
  biasSd: number;
  repeatabilitySd: number;
  inControlPartSd: number;
  subgroupSize: number;
  subgroupCount: number;
  rules: MsaEmpShiftRules;
  curve?: { input: MsaEmpShiftAxis; lower: number; upper: number; points: number };
}

export interface MsaEmpShiftIdentity {
  analysisKind: "msa";
  analysisId: string;
  datasetId: string;
  generation: number;
  configRevision: number;
  requestFingerprint: string;
  basisToken: string;
  profileRequestId: string;
}
export interface MsaEmpShiftRequest {
  identity: MsaEmpShiftIdentity;
  settings: MsaEmpShiftSettings;
}
export interface MsaEmpShiftEstimate { probability: number; standardError: number }
export interface MsaEmpShiftResponse extends MsaEmpShiftRequest {
  detection: MsaEmpShiftEstimate;
  falseAlarm: MsaEmpShiftEstimate;
  chartSigma: number;
  method: "analytic" | "quasiRandom";
  paths: number;
  batches: number;
  work: number;
  freshHistory: boolean;
  curve: { input: number; detection: MsaEmpShiftEstimate; falseAlarm: MsaEmpShiftEstimate; chartSigma: number }[];
}
export interface MsaEmpShiftBasis {
  token: string;
  defaults: MsaEmpShiftSettings;
  fitReused: boolean;
}

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function shape(value: unknown, required: string[], optional: string[] = []): value is Record<string, unknown> {
  return record(value) && required.every((key) => Object.prototype.hasOwnProperty.call(value, key))
    && Object.keys(value).every((key) => required.includes(key) || optional.includes(key));
}

function finite(value: unknown, lower = -Number.MAX_VALUE, upper = Number.MAX_VALUE): value is number {
  return typeof value === "number" && Number.isFinite(value) && value >= lower && value <= upper;
}

function integer(value: unknown, lower: number, upper: number): value is number {
  return finite(value, lower, upper) && Number.isInteger(value);
}

export function isValidMsaEmpShiftSettings(value: unknown): value is MsaEmpShiftSettings {
  const continuous = ["meanShift","shiftedPartSd","biasSd","repeatabilitySd","inControlPartSd"];
  const ruleKeys = ["rule1","rule2","rule3","rule4","rule5","rule6","rule7","rule8"];
  if (!shape(value, ["schemaVersion",...continuous,"subgroupSize","subgroupCount","rules"], ["curve"])
    || value.schemaVersion !== 1 || !finite(value.meanShift)
    || !continuous.slice(1).every((key) => finite(value[key], 0))
    || !integer(value.subgroupSize, 1, 10000) || !integer(value.subgroupCount, 1, 256)
    || !shape(value.rules, ruleKeys)) return false;
  for (const [index, key] of ruleKeys.entries()) {
    const r = value.rules[key];
    const threshold = [0,4,5,6,7].includes(index);
    const count = index === 4 || index === 5;
    if (!shape(r, ["enabled",...(index > 0 ? ["window"] : []),
      ...(threshold ? ["threshold"] : []),...(count ? ["count"] : [])])
      || typeof r.enabled !== "boolean"
      || threshold && !finite(r.threshold, Number.MIN_VALUE, 12)
      || index > 0 && !integer(r.window, index === 3 ? 3 : index <= 2 ? 2 : 1, 256)
      || count && (!integer(r.count, 1, 256) || !finite(r.window) || r.count > r.window)) return false;
  }
  if (value.inControlPartSd === 0 && value.biasSd === 0 && value.repeatabilitySd === 0) return false;
  let curvePoints = 0;
  if (value.curve !== undefined) {
    const c = value.curve;
    if (!shape(c, ["input","lower","upper","points"]) || typeof c.input !== "string"
      || !continuous.includes(c.input) || !finite(c.lower) || !finite(c.upper) || c.lower >= c.upper
      || !integer(c.points, 2, 21) || c.input !== "meanShift" && c.lower < 0) return false;
    if (c.lower === 0 && ["inControlPartSd","biasSd","repeatabilitySd"].includes(c.input)
      && ["inControlPartSd","biasSd","repeatabilitySd"].every((key) => key === c.input || value[key] === 0)) return false;
    curvePoints = c.points;
  }
  const sequence = Object.entries(value.rules).some(([key, r]) => key !== "rule1" && record(r) && r.enabled);
  return !sequence || (curvePoints + 2) * 65536 * value.subgroupCount <= 16777216;
}
