import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { OcCurveEditorItem } from "@/components/analysis/adapters/ocCurveAnalysisAdapter";
import { Button, Checkbox, Field, Select, TextField } from "@/components/ui";
import type { DatasetMeta } from "@/types/data";
import { createOcCurveDefinition, isOcCurveDefinition, type OcCurveDefinition, type OcQualityLevel } from "@/types/ocCurve";
import "./ocCurve.css";

function draftFromDefinition(d: OcCurveDefinition) {
  const level = (value: OcQualityLevel | undefined) => value === undefined ? ""
    : String(value.kind === "fraction" ? value.value * 100 : value.value);
  return {
    model: d.model.type, lotSize: d.model.type === "hypergeometric" ? String(d.model.lotSize) : "1000",
    plans: d.plans.map((p) => ({ id: p.id, name: p.name, n: String(p.sampleSize), c: String(p.acceptanceNumber) })),
    lower: String(d.plotRange.lowerPercent), upper: String(d.plotRange.upperPercent),
    evaluations: d.evaluationPoints.map((p) => level(p)),
    risks: d.riskPoints !== null, aql: level(d.riskPoints?.aql), ltpd: level(d.riskPoints?.ltpd),
    alpha: d.riskPoints?.alphaTarget == null ? "" : String(d.riskPoints.alphaTarget * 100),
    beta: d.riskPoints?.betaTarget == null ? "" : String(d.riskPoints.betaTarget * 100),
  };
}
type Draft = ReturnType<typeof draftFromDefinition>;

function definitionFromDraft(d: Draft): OcCurveDefinition | null {
  const number = (raw: string) => raw.trim() === "" ? NaN : Number(raw);
  const level = (raw: string): OcQualityLevel => d.model === "binomial"
    ? { kind: "fraction", value: number(raw) / 100 } : { kind: "lotCount", value: number(raw) };
  const definition: OcCurveDefinition = {
    kind: "ocCurve", model: d.model === "binomial" ? { type: "binomial" }
      : { type: "hypergeometric", lotSize: number(d.lotSize) },
    plans: d.plans.map((p) => ({ id: p.id, name: p.name.trim(), sampleSize: number(p.n), acceptanceNumber: number(p.c) })),
    plotRange: { lowerPercent: number(d.lower), upperPercent: number(d.upper) },
    evaluationPoints: d.evaluations.map(level),
    riskPoints: !d.risks ? null : { aql: level(d.aql), ltpd: level(d.ltpd),
      alphaTarget: d.alpha.trim() === "" ? null : number(d.alpha) / 100,
      betaTarget: d.beta.trim() === "" ? null : number(d.beta) / 100 },
  };
  return isOcCurveDefinition(definition) ? definition : null;
}

export function OcCurveDialog({ dataset, defaultName, initialValue, onCancel, onSubmit }: {
  dataset: DatasetMeta; defaultName: string; initialValue?: OcCurveEditorItem;
  onCancel: () => void; onSubmit: (name: string, value: OcCurveEditorItem) => Promise<void>;
}) {
  const { t, i18n } = useTranslation();
  const titleId = useId(), form = useRef<HTMLFormElement>(null), submitting = useRef(false);
  const [draft, setDraft] = useState(() => draftFromDefinition(initialValue?.definition ?? createOcCurveDefinition()));
  const [name, setName] = useState(defaultName), [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null), [modelNotice, setModelNotice] = useState(false);
  const f = (value: number) => new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 4 }).format(value);
  const finite = draft.model === "hypergeometric";
  const patch = <K extends keyof Draft>(key: K, value: Draft[K]) => setDraft((d) => ({ ...d, [key]: value }));
  const updatePlan = (id: string, key: "name" | "n" | "c", value: string) =>
    setDraft((d) => ({ ...d, plans: d.plans.map((p) => p.id === id ? { ...p, [key]: value } : p) }));
  const movePlan = (index: number, offset: number) => setDraft((d) => {
    const plans = [...d.plans];
    [plans[index], plans[index + offset]] = [plans[index + offset], plans[index]];
    return { ...d, plans };
  });
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    form.current?.querySelector<HTMLElement>("input:not(:disabled),select:not(:disabled),button:not(:disabled)")?.focus();
    return () => previous?.focus();
  }, []);
  const qualityInput = (label: string, value: string, onChange: (value: string) => void) => <Field label={label}>
    <TextField type="number" step={finite ? 1 : "any"} min={0} max={finite ? Number(draft.lotSize) : 100}
      value={value} onChange={(e) => onChange(e.target.value)} />
    {finite && value.trim() !== "" && Number.isSafeInteger(Number(value)) && Number(draft.lotSize) > 0
      && Number(value) >= 0 && Number(value) <= Number(draft.lotSize)
      && <div className="ui-field-description">{t("ocCurve.impliedPercent", { percent: f(Number(value) / Number(draft.lotSize) * 100) })}</div>}
  </Field>;
  return <div className="sp-dialog-overlay">
    <form ref={form} className="sp-dialog sp-oc-dialog" role="dialog" aria-modal="true" aria-labelledby={titleId}
      aria-busy={busy} noValidate onKeyDown={(e) => {
        if (e.key === "Escape") { e.stopPropagation(); if (!submitting.current) onCancel(); }
        if (e.key === "Tab") {
          const nodes = form.current?.querySelectorAll<HTMLElement>("input:not(:disabled),select:not(:disabled),button:not(:disabled)");
          if (!nodes?.length) return;
          if (e.shiftKey && document.activeElement === nodes[0]) { e.preventDefault(); nodes[nodes.length - 1].focus(); }
          else if (!e.shiftKey && document.activeElement === nodes[nodes.length - 1]) { e.preventDefault(); nodes[0].focus(); }
        }
      }} onSubmit={async (e) => {
        e.preventDefault();
        if (submitting.current) return;
        const definition = definitionFromDraft(draft);
        if (!definition || !name.trim()) { setError(t("ocCurve.invalidDefinition")); return; }
        submitting.current = true; setBusy(true); setError(null);
        try { await onSubmit(name.trim(), { sourceDatasetId: dataset.id, definition }); }
        catch (cause: unknown) { setError(cause instanceof Error ? cause.message : String(cause)); }
        finally { submitting.current = false; setBusy(false); }
      }}>
      <div className="sp-dialog-title" id={titleId}>{t("ocCurve.title")}</div>
      <div className="sp-dialog-body">
        <Field label={t("msa.name")}><TextField value={name} onChange={(e) => setName(e.target.value)}
          required disabled={busy || !!initialValue} /></Field>
        <p>{t("ocCurve.context")}</p>
        <p>{t("ocCurve.illustrative")}</p>
        <fieldset disabled={busy} className="sp-oc-fields">
          <legend>{t("ocCurve.model")}</legend>
          <Select label={t("ocCurve.model")} value={draft.model} onChange={(e) => {
            const model = e.target.value;
            if (model !== "binomial" && model !== "hypergeometric") return;
            setDraft((d) => ({ ...d, model, evaluations: [], risks: false, aql: "", ltpd: "", alpha: "", beta: "" }));
            setModelNotice(true);
          }}>
            <option value="binomial">{t("ocCurve.models.binomial")}</option>
            <option value="hypergeometric">{t("ocCurve.models.hypergeometric")}</option>
          </Select>
          {finite && <Field label={t("ocCurve.lotSize")} hint={t("ocCurve.lotBounds")}>
            <TextField type="number" step={1} min={1} max={1_000_000} value={draft.lotSize}
              onChange={(e) => patch("lotSize", e.target.value)} />
          </Field>}
          <p>{t(finite ? "ocCurve.hypergeometricHelp" : "ocCurve.binomialHelp")}</p>
          <p>{t("ocCurve.unitsHelp")}</p>
          {modelNotice && <p role="status">{t("ocCurve.modelChanged")}</p>}
        </fieldset>
        <fieldset disabled={busy} className="sp-oc-fields">
          <legend>{t("ocCurve.plans")}</legend>
          <p>{t("ocCurve.planBounds")}</p>
          {draft.plans.map((plan, index) => <fieldset key={plan.id} className="sp-oc-fields">
            <legend>{plan.name || t("ocCurve.plan")}</legend>
            <div className="sp-oc-input-grid">
              <Field label={t("ocCurve.planName")}><TextField value={plan.name} maxLength={80}
                onChange={(e) => updatePlan(plan.id, "name", e.target.value)} /></Field>
              <Field label={t("ocCurve.n")}><TextField type="number" step={1} min={1} max={10_000}
                value={plan.n} onChange={(e) => updatePlan(plan.id, "n", e.target.value)} /></Field>
              <Field label={t("ocCurve.ac")}><TextField type="number" step={1} min={0}
                value={plan.c} onChange={(e) => updatePlan(plan.id, "c", e.target.value)} /></Field>
            </div>
            {Number.isSafeInteger(Number(plan.c)) && plan.c.trim() !== "" && <p>
              {t("ocCurve.reValue", { count: f(Number(plan.c) + 1) })}
              {Number(plan.n) === Number(plan.c) && ` ${t("ocCurve.alwaysAccept")}`}
            </p>}
            {finite && Number(plan.n) >= 1 && Number(plan.n) <= Number(draft.lotSize) && <p>
              {t("ocCurve.samplingFraction", { percent: f(Number(plan.n) / Number(draft.lotSize) * 100),
                n: f(Number(plan.n)), N: f(Number(draft.lotSize)) })}
            </p>}
            <div className="sp-oc-actions">
              <Button size="small" disabled={index === 0} onClick={() => movePlan(index, -1)}>{t("ocCurve.moveUp", { plan: plan.name })}</Button>
              <Button size="small" disabled={index === draft.plans.length - 1} onClick={() => movePlan(index, 1)}>{t("ocCurve.moveDown", { plan: plan.name })}</Button>
              <Button size="small" disabled={draft.plans.length === 1}
                onClick={() => patch("plans", draft.plans.filter((p) => p.id !== plan.id))}>{t("ocCurve.removePlan", { plan: plan.name })}</Button>
            </div>
          </fieldset>)}
          <Button disabled={draft.plans.length === 8} onClick={() => patch("plans", [...draft.plans,
            { id: crypto.randomUUID(), name: String.fromCharCode(65 + draft.plans.length), n: "50", c: "1" }])}>{t("ocCurve.addPlan")}</Button>
        </fieldset>
        <fieldset disabled={busy} className="sp-oc-fields">
          <legend>{t("ocCurve.range")}</legend>
          <div className="sp-oc-input-grid">
            <Field label={t("ocCurve.lowerPercent")}><TextField type="number" step="any" min={0} max={100}
              value={draft.lower} onChange={(e) => patch("lower", e.target.value)} /></Field>
            <Field label={t("ocCurve.upperPercent")}><TextField type="number" step="any" min={0} max={100}
              value={draft.upper} onChange={(e) => patch("upper", e.target.value)} /></Field>
          </div>
          <p>{t("ocCurve.rangeHelp")}</p>
        </fieldset>
        <fieldset disabled={busy} className="sp-oc-fields">
          <legend>{t("ocCurve.evaluations")}</legend>
          <p>{t("ocCurve.evaluationHelp")}</p>
          {draft.evaluations.map((value, index) => <div key={index} className="sp-oc-actions">
            {qualityInput(t(finite ? "ocCurve.lotLevel" : "ocCurve.percentLevel", { index: index + 1 }), value,
              (raw) => patch("evaluations", draft.evaluations.map((v, i) => i === index ? raw : v)))}
            <Button onClick={() => patch("evaluations", draft.evaluations.filter((_, i) => i !== index))}>
              {t("ocCurve.removeLevel", { index: index + 1 })}</Button>
          </div>)}
          <Button disabled={draft.evaluations.length === 8}
            onClick={() => patch("evaluations", [...draft.evaluations, ""])}>{t("ocCurve.addLevel")}</Button>
        </fieldset>
        <fieldset disabled={busy} className="sp-oc-fields">
          <legend>{t("ocCurve.risks")}</legend>
          <Checkbox checked={draft.risks} onChange={(e) => patch("risks", e.target.checked)}>{t("ocCurve.evaluateRisks")}</Checkbox>
          <p>{t("ocCurve.riskHelp")}</p>
          {draft.risks && <div className="sp-oc-input-grid">
            {qualityInput(t(finite ? "ocCurve.aqlCount" : "ocCurve.aqlPercent"), draft.aql, (raw) => patch("aql", raw))}
            {qualityInput(t(finite ? "ocCurve.ltpdCount" : "ocCurve.ltpdPercent"), draft.ltpd, (raw) => patch("ltpd", raw))}
            <Field label={t("ocCurve.alphaTarget")} hint={t("ocCurve.targetHelp")}>
              <TextField type="number" step="any" min={0} max={100} value={draft.alpha} onChange={(e) => patch("alpha", e.target.value)} />
            </Field>
            <Field label={t("ocCurve.betaTarget")} hint={t("ocCurve.targetHelp")}>
              <TextField type="number" step="any" min={0} max={100} value={draft.beta} onChange={(e) => patch("beta", e.target.value)} />
            </Field>
          </div>}
        </fieldset>
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="sp-dialog-footer">
        <Button onClick={onCancel} disabled={busy}>{t("common.cancel")}</Button>
        <Button type="submit" variant="primary" disabled={busy || !name.trim()}>
          {t(busy ? "ocCurve.running" : initialValue ? "common.apply" : "msa.create")}
        </Button>
      </div>
    </form>
  </div>;
}
