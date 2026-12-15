import catalog from './CATALOG.json';
import incomplete from './BOX_BEHNKEN_INCOMPLETE_BLOCKS.json';
import { evaluate, optimal, range, type Matrix } from './model';

export const methods = ['full', 'fraction', 'dsd', 'ccd', 'bb', 'mix', 'optimal', 'blocked', 'split', 'taguchi', 'lhs', 'ofat'] as const;
export type Method = typeof methods[number];
export const defaults = { method: 'full' as Method, factors: 'A: -1, 1\nB: -1, 1\nC: -1, 1', runs: 8, centers: 0, reps: 1, seed: 42, effect: 1, random: true, fold: false, firstOnly: false, small: false, face: false };
const designs = catalog as unknown as Record<number, [number, number[]][]>;
const blocks: Record<number, Matrix> = incomplete;
const binary = [-1, 1];
function grid(levels: Matrix) {
  if (levels.reduce((n, a) => n * a.length, 1) > 4096) throw Error('limit');
  return levels.reduce<Matrix>((rows, a) => rows.flatMap(r => a.map(v => [...r, v])), [[]]);
}
function fraction(k: number, small: boolean) {
  const options = designs[k];
  const [base, masks] = options[small ? 0 : options.length - 1];
  // Close the defining relation under symmetric difference.
  const group = [0];
  masks.forEach((mask, i) => {
    const word = mask | (1 << (base + i));
    group.push(...group.map(v => v ^ word));
  });
  const resolution = Math.min(...group.slice(1).map(w => w.toString(2).split('1').length - 1));
  const rows = grid(range(base).map(() => binary)).map(r => [...r, ...masks.map(mask =>
    r.reduce((sign, v, i) => mask & (1 << i) ? sign * v : sign, 1))]);
  return { rows, resolution };
}

// Paley conference matrices have mutually orthogonal columns. Project
// away unused columns, append the sign reversal and one center.
function screening(k: number) {
  const q = k <= 6 ? 5 : k <= 8 ? 7 : 11;
  const residues = new Set(range(q).map(i => i * i % q));
  const c = range(q + 1).map(i => range(k).map(j => {
    if (i === j) return 0;
    if (!i || !j) return 1;
    return residues.has((i - j + q) % q) ? 1 : -1;
  }));
  return [...c, ...c.map(r => r.map(x => -x)), range(k).map(() => 0)];
}

function simplex(k: number, total: number): Matrix {
  if (k === 1) return [[total]];
  return range(total + 1).flatMap(i => simplex(k - 1, total - i).map(row => [i, ...row]));
}

export function generate(o: typeof defaults) {
  const { method: m, runs: n, centers, reps } = o;
  const lines = o.factors.trim().split(/\n/);
  const k = lines.length;
  if (k < 2 || k > 12 || (['fraction', 'dsd', 'bb'].includes(m) && k < 3) ||
    (m === 'bb' && k > 7) || (m === 'taguchi' && k > 7)) throw Error('count');
  const idx = range(k);
  const names = lines.map(l => l.split(':')[0].trim());
  const headers = ['Run', 'Standard', 'Block', 'Plot', ...names, 'Y'];
  if (new Set(headers.map(x => x.toLowerCase())).size !== headers.length ||
    names.some(x => !x || x.length > 64 || /["\x00-\x1f]/.test(x) || ['_row_id', '_row_order'].includes(x.toLowerCase()))) throw Error('names');
  const mixture = m === 'mix';
  const nominal = new Map<number, string[]>();
  const levels = lines.map((line, j) => {
    if (mixture) return [0, 1];
    const parts = line.split(':');
    const tokens = parts[1]?.split(',').map(s => s.trim()) ?? [];
    if (parts.length === 2 && tokens.some(s => isNaN(Number(s))) &&
      tokens.every(s => s.length > 0 && s.length <= 64 && isNaN(Number(s))) &&
      new Set(tokens).size === tokens.length && tokens.length >= 2 && tokens.length <= 12 &&
      ['full', 'fraction', 'optimal', 'blocked', 'split'].includes(m) &&
      (m !== 'fraction' || tokens.length === 2)) {
      if (centers > 0 && m !== 'split') throw Error('nominal');
      nominal.set(j, tokens);
      return range(tokens.length);
    }
    const a = tokens.map(s => s ? Number(s) : NaN);
    if (parts.length !== 2 || a.length < 2 || a.length > 12 ||
      (!['full', 'optimal', 'blocked', 'split'].includes(m) && a.length !== 2) ||
      a.some((v, i) => !Number.isFinite(v) || Math.abs(v) > 1e12 || (i > 0 && v <= a[i - 1]))) throw Error('levels');
    return a;
  });
  if (![n, centers, reps, o.seed].every(Number.isSafeInteger) || centers < 0 || centers > 100 ||
    reps < 1 || reps > 100 || n < 2 || n > 4096 || !(o.effect > 0 && Number.isFinite(o.effect))) throw Error('invalid');
  if ((m === 'split' || m === 'blocked') && reps < 2) throw Error('repeat');
  let seed = o.seed >>> 0;
  const random = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
  function shuffle<T>(a: T[]) {
    for (let i = a.length - 1; i > 0; i--) {
      const j = Math.floor(random() * (i + 1))
        ;[a[i], a[j]] = [a[j], a[i]];
    }
    return a;
  }
  const low = levels.map(a => a[0]), span = levels.map(a => a[a.length - 1] - a[0]);
  const coded = levels.map((a, j) => a.map(v => 2 * (v - low[j]) / span[j] - 1));
  const modelNames = names.flatMap((name, j) => nominal.get(j)?.slice(0, -1).map(s => name + '[' + s + ']') ?? [name]);
  const groups = idx.flatMap(j => range((nominal.get(j)?.length ?? 2) - 1).map(() => j));
  if (modelNames.length > 16) throw Error('nominal');
  function encode(row: number[]) {
    return row.flatMap((v, j) => {
      const labels = nominal.get(j);
      if (!labels) return [v];
      const pos = coded[j].indexOf(v);
      return range(labels.length - 1).map(i => pos === labels.length - 1 ? -1 : Number(i === pos));
    });
  }
  const zero = idx.map(() => 0);
  const axes = idx.flatMap(j => binary.map(v => idx.map(i => i === j ? v : 0)));
  const quadratic = m === 'ccd' || m === 'bb';
  let resolution: number | undefined, repeated = false;
  let base: Matrix;
  switch (m) {
    case 'fraction': {
      const fractionDesign = fraction(k, o.small);
      base = fractionDesign.rows;
      resolution = fractionDesign.resolution;
      if (o.fold) {
        const extra = base.map(r => r.map((x, i) => o.firstOnly && i > 0 ? x : -x));
        repeated = base.some(r => r.every((x, i) => x === extra[0][i]));
        base.push(...extra);
      }
      break;
    }
    case 'dsd': base = screening(k); break;
    case 'ccd': {
      const alpha = o.face ? 1 : 2 ** (k / 4);
      base = [...grid(coded), ...axes.map(r => r.map(x => x * alpha))];
      break;
    }
    case 'bb':
      base = (blocks[k] ?? idx.flatMap(i => idx.slice(i + 1).map(j => [i, j])))
        .flatMap(group => grid(idx.map(i => group.includes(i) ? binary : [0])));
      break;
    case 'mix':
      if (n > 6) throw Error('degree');
      base = simplex(k, n).map(r => r.map(x => x / n));
      break;
    case 'optimal': base = optimal(grid(coded), n, encode); break;
    case 'taguchi': {
      // L8 control array crossed with a two-level outer noise array.
      const control = range(8).map(i => idx.map(j => {
        const mask = i & (j + 1);
        const parity = (mask ^ (mask >> 1) ^ (mask >> 2)) & 1;
        return parity ? 1 : -1;
      }));
      base = control.flatMap(r => binary.map(noise => [...r, noise]));
      break;
    }
    case 'lhs': {
      const columns = idx.map(() => shuffle(range(n)).map(i => 2 * (i + random()) / n - 1));
      base = range(n).map(i => columns.map(c => c[i]));
      break;
    }
    case 'ofat': base = [zero, ...axes]; break;
    default: base = grid(coded);
  }
  if (m === 'taguchi' && names.some(x => x.toLowerCase() === 'noise')) throw Error('names');
  if (!['mix', 'split', 'taguchi'].includes(m)) base.push(...range(centers).map(() => zero));
  if (base.length * reps > 4096) throw Error('limit');
  const ordered = range(reps).flatMap(b => {
    const rows = base.map((row, i) => ({ row, standard: b * base.length + i + 1, block: b + 1, plot: 0 }));
    if (m !== 'split') return o.random ? shuffle(rows) : rows;
    const groups = coded[0].map(x => rows.filter(r => r.row[0] === x));
    return (o.random ? shuffle(groups) : groups).flatMap((group, g) =>
      (o.random ? shuffle(group) : group).map(r => ({ ...r, plot: b * groups.length + g + 1 })));
  });
  const split = m === 'split', noise = m === 'taguchi';
  const columnNames = ['Run', 'Standard', 'Block', ...(split ? ['Plot'] : []), ...names, ...(noise ? ['Noise'] : []), 'Y'];
  const rows = ordered.map(({ row, standard, block, plot }, i) => [
    i + 1, standard, block, ...(split ? [plot] : []), ...row.map((x, j) => {
      if (mixture || j === k) return x;
      const pos = coded[j].indexOf(x);
      if (nominal.has(j)) return nominal.get(j)![pos];
      return pos < 0 ? low[j] + (x + 1) * span[j] / 2 : levels[j][pos];
    }), null]);
  const stats = evaluate(ordered.map(r => encode(r.row)), noise ? [...modelNames, 'Noise'] : modelNames, o.effect, mixture, quadratic, groups);
  if (split) stats.power = [];
  const columnTypes = rows[0].map(v => typeof v === 'string' ? 'VARCHAR' : 'DOUBLE');
  return { resolution, repeated, columnNames, columnTypes, rows, stats, names: noise ? [...modelNames, 'Noise'] : modelNames };
}
