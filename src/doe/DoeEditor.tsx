import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, Checkbox, NumberField, Select, TextField } from '@/components/ui';
import { defaults, generate, methods, type Method } from './design';
import type { DoeDocument } from './documents';
import './doe.css';

interface Props {
  document: DoeDocument;
  readOnly: boolean;
  rename: (name: string) => void;
  change: (options: typeof defaults) => void;
  create: (design: ReturnType<typeof generate>, method: string) => Promise<void>;
}

export function DoeEditor({ document, readOnly, rename, change: changeOptions, create }: Props) {
  const { t } = useTranslation();
  const label = (key: string) => t('doe.' + key);
  const o = document.options;
  const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, fail] = useState('');
  const result = useMemo(() => {
    try { return { data: generate(o) }; } catch (e) { return { problem: (e as Error).message }; }
  }, [o]);
  const d = result.data, m = o.method;
  function update(change: Partial<typeof defaults>) {
    fail('');
    try { changeOptions({ ...o, ...change }); } catch (e) { fail(String(e)); }
  }
  function number(key: 'runs' | 'seed' | 'reps' | 'centers' | 'effect', caption: string = key) {
    return <NumberField label={label(caption)} value={Number.isNaN(o[key]) ? '' : o[key]}
      step={key === 'effect' ? 'any' : 1} onValueChange={v => update({ [key]: v ?? NaN })} />;
  }
  function check(key: 'random' | 'firstOnly' | 'fold' | 'face' | 'small') {
    return <Checkbox checked={o[key]} onChange={e => update({ [key]: e.target.checked })}>{label(key)}</Checkbox>;
  }
  async function submit() {
    if (!d || busy || readOnly) return;
    setBusy(true);
    try { await create(d, label(m)); } catch (e) { fail(String(e)); } finally { setBusy(false); }
  }
  return <section className="doe-editor" aria-label={document.name}>
    <header className="doe-toolbar">
      <i className="fa-solid fa-flask" aria-hidden="true" />
      {editing && !readOnly ? (
        <TextField autoFocus aria-label={t('common.rename')} defaultValue={document.name}
          onFocus={e => e.target.select()}
          onKeyDown={e => {
            e.stopPropagation();
            if (e.nativeEvent.isComposing) return;
            if (e.key === 'Escape') { e.currentTarget.value = document.name; e.currentTarget.blur(); }
            if (e.key === 'Enter') e.currentTarget.blur();
          }}
          onBlur={e => {
            setEditing(false);
            if (e.currentTarget.value === document.name) return;
            try { rename(e.currentTarget.value); fail(''); } catch (err) { fail(String(err)); }
          }} />
      ) : <div className="doe-name">
        <strong>{document.name}</strong>
        {!readOnly && <Button variant="icon" disabled={busy} aria-label={t('common.rename')}
          title={t('common.rename')} onClick={() => setEditing(true)}>
          <i className="fa-solid fa-pen" aria-hidden="true" />
        </Button>}
      </div>}
      <Button variant="primary" disabled={readOnly || busy || !d} onClick={submit}>{label('create')}</Button>
    </header>
    {error && <span role="alert">{error}</span>}
    <div className="doe-body">
      <fieldset disabled={busy || readOnly}>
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
          <div className="doe-metrics">
            <span><b>{d.rows.length}</b> {label('total')}</span>
            <span>{label('rank')} <b>{d.stats.rank}/{d.stats.p}</b></span>
            <span>D <b>{d.stats.d.toFixed(4)}</b></span>
          </div>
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
  </section>;
}
