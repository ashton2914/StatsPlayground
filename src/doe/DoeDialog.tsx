import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, Checkbox, NumberField, Select } from '@/components/ui';
import { defaults, generate, methods, type Method } from './design';
import './doe.css';

interface Props {
  close: () => void;
  create: (design: ReturnType<typeof generate>, method: string) => Promise<void>;
}

export function DoeDialog({ close, create }: Props) {
  const { t } = useTranslation();
  const label = (key: string) => t('doe.' + key);
  const dialog = useRef<HTMLDialogElement>(null);
  const [o, set] = useState(defaults);
  const [busy, setBusy] = useState(false);
  const [error, fail] = useState('');
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    return () => el.close();
  }, []);
  const result = useMemo(() => {
    try { return { data: generate(o) }; } catch (e) { return { problem: (e as Error).message }; }
  }, [o]);
  const d = result.data, m = o.method;
  function update(change: Partial<typeof defaults>) {
    fail('');
    set({ ...o, ...change });
  }
  function number(key: 'runs' | 'seed' | 'reps' | 'centers' | 'effect', caption: string = key) {
    return <NumberField label={label(caption)} value={Number.isNaN(o[key]) ? '' : o[key]}
      step={key === 'effect' ? 'any' : 1} onValueChange={v => update({ [key]: v ?? NaN })} />;
  }
  function check(key: 'random' | 'firstOnly' | 'fold' | 'face' | 'small') {
    return <Checkbox checked={o[key]} onChange={e => update({ [key]: e.target.checked })}>{label(key)}</Checkbox>;
  }
  async function submit() {
    if (!d || busy) return;
    setBusy(true);
    try { await create(d, label(m)); close(); } catch (e) { fail(String(e)); setBusy(false); }
  }
  return <dialog ref={dialog} className="sp-dialog doe-dialog" aria-labelledby="doe-title"
    onCancel={e => { e.preventDefault(); if (!busy) close(); }} onKeyDown={e => e.stopPropagation()}>
    <div className="sp-dialog-header"><strong id="doe-title">{label('title')}</strong></div>
    <div className="sp-dialog-body doe-body">
      <fieldset disabled={busy}>
        <Select label={label('method')} value={m} onChange={e => {
          const method = e.target.value as Method;
          update({
            method, centers: ['bb', 'ccd'].includes(method) ? 3 : 0,
            reps: ['blocked', 'split'].includes(method) ? 2 : 1, runs: method === 'mix' ? 3 : 8
          });
        }}>{methods.map(x => <option key={x} value={x}>{label(x)}</option>)}</Select>
        <label>{label(m === 'mix' ? 'components' : 'factors')}
          <textarea rows={5} value={o.factors} onChange={e => update({ factors: e.target.value })} />
        </label>
        {['full', 'fraction', 'optimal', 'blocked', 'split'].includes(m) && <small>{label('nominal')}</small>}
        <div className="doe-grid">
          {['mix', 'lhs', 'optimal'].includes(m) && number('runs', m === 'mix' ? 'degreeLabel' : 'runs')}
          {number('reps')}
          {!['mix', 'taguchi', 'split'].includes(m) && number('centers')}
          {number('seed')}
          {!['mix', 'split'].includes(m) && number('effect')}
        </div>
        {check('random')}
        {m === 'fraction' && <>{check('small')}{check('fold')}{o.fold && check('firstOnly')}</>}
        {m === 'ccd' && check('face')}
      </fieldset>
      <section aria-live="polite">
        {result.problem && <p role="alert">{label(result.problem)}</p>}
        {d && <>
          <strong>{d.rows.length} {label('total')} · {label('rank')} {d.stats.rank}/{d.stats.p} · D {d.stats.d.toFixed(4)}</strong>
          <p>{label(m === 'mix' ? 'linear' : m === 'ccd' || m === 'bb' ? 'quadratic' : 'main')}</p>
          {d.resolution && <p>{label('resolution')} {d.resolution}</p>}
          {d.repeated && <p role="alert">{label('repeated')}</p>}
          {d.stats.rank < d.stats.p && <p role="alert">{label('singular')}</p>}
          {d.stats.power.length > 0 && <p>{label('power')}<br />{d.stats.power.map((v, i) => d.names[i] + ' ' + (100 * v).toFixed(1) + '%').join(' · ')}</p>}
          {d.stats.aliases.length > 0 && <details open><summary>{label('aliases')} ({d.stats.aliases.length})</summary>
            {d.stats.aliases.join(' · ')}</details>}
          <p>{label('preview')}</p>
          <div className="doe-scroll"><table><thead><tr>{d.columnNames.map(c => <th key={c}>{c}</th>)}</tr></thead>
            <tbody>{d.rows.slice(0, 100).map((r, i) => <tr key={i}>{r.map((v, j) => <td key={j}>{typeof v === 'number' ? Number(v.toPrecision(6)) : v}</td>)}</tr>)}</tbody>
          </table></div>
        </>}
      </section>
    </div>
    <div className="sp-dialog-actions">
      {error && <span role="alert">{error}</span>}
      <Button disabled={busy} onClick={close}>{label('cancel')}</Button>
      <Button variant="primary" disabled={busy || !d} onClick={submit}>{label('create')}</Button>
    </div>
  </dialog>;
}
