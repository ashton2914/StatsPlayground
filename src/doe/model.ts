export type Matrix = number[][];
export const range = (n: number) => Array.from({ length: n }, (_, i) => i);
const dot = (a: number[], b: number[]) => a.reduce((s, x, i) => s + x * b[i], 0);
const transpose = (x: Matrix) => x[0].map((_, j) => x.map(row => row[j]));

// Pivoted elimination on X'X, retaining the inverse for coefficient variances.
function information(x: Matrix) {
  const cols = transpose(x);
  const p = cols.length;
  const a = cols.map((u, i) => [...cols.map(v => dot(u, v)), ...range(p).map(j => Number(i === j))]);
  let rank = 0, logDet = 0;
  for (let j = 0; j < p; j++) {
    let best = rank;
    for (let i = rank + 1; i < p; i++) if (Math.abs(a[i][j]) > Math.abs(a[best][j])) best = i;
    const pivot = a[best][j];
    if (Math.abs(pivot) < 1e-9) continue;
    logDet += Math.log(Math.abs(pivot));
    const row = a[best].map(v => v / pivot);
    a[best] = a[rank];
    a[rank] = row;
    for (let i = 0; i < p; i++) if (i !== rank) {
      const mult = a[i][j];
      for (let k = j; k < 2 * p; k++) a[i][k] -= mult * row[k];
    }
    rank++;
  }
  return { rank, inverse: a.map(row => row.slice(p)), d: rank === p ? Math.exp(logDet / p) / x.length : 0 };
}

// Select independent rows first, then maximize determinant gain. Exchange
// ratios use the rank-two determinant lemma for removing u and adding v.
export function optimal(pool: Matrix, n: number, encode: (row: number[]) => number[]) {
  const x = pool.map(row => [1, ...encode(row)]);
  if (n < x[0].length || n > pool.length || pool.length * n > 65536 || n > 256) throw Error('budget');
  const chosen: number[] = [];
  const residual = x.map(row => row.slice());
  const info = () => information(chosen.map(i => x[i]));
  while (chosen.length < n) {
    const inverse = chosen.length >= x[0].length ? info().inverse : null;
    let best = -1, score = -1;
    x.forEach((v, i) => {
      if (chosen.includes(i)) return;
      const gain = inverse ? dot(v, inverse.map(r => dot(r, v))) : dot(residual[i], residual[i]);
      if (gain > score) { best = i; score = gain; }
    });
    if (score < 1e-10) throw Error('budget');
    chosen.push(best);
    if (!inverse) {
      const unit = residual[best].map(v => v / Math.sqrt(score));
      residual.forEach(r => {
        const scale = dot(r, unit);
        unit.forEach((u, j) => r[j] -= scale * u);
      });
    }
  }
  for (let pass = 0; pass < 30; pass++) {
    const { inverse } = info();
    const projected = x.map(v => inverse.map(r => dot(r, v)));
    const h = x.map((v, i) => dot(v, projected[i]));
    const used = new Set(chosen);
    let gain = 1 + 1e-9, slot = -1, next = -1;
    chosen.forEach((i, k) => x.forEach((v, j) => {
      if (used.has(j)) return;
      const ratio = (1 - h[i]) * (1 + h[j]) + dot(v, projected[i]) ** 2;
      if (ratio > gain) { gain = ratio; slot = k; next = j; }
    }));
    if (slot < 0) break;
    chosen[slot] = next;
  }
  return chosen.map(i => pool[i]);
}

// Standard normal CDF, Abramowitz & Stegun 26.2.17.
function normal(z: number) {
  const t = 1 / (1 + 0.2316419 * Math.abs(z));
  const tail = Math.exp(-z * z / 2) / Math.sqrt(2 * Math.PI) * t *
    (0.319381530 + t * (-0.356563782 + t * (1.781477937 + t * (-1.821255978 + t * 1.330274429))));
  return z < 0 ? tail : 1 - tail;
}

export function evaluate(rows: Matrix, names: string[], effect: number, mixture: boolean, quadratic: boolean, groups: number[]) {
  const main = transpose(rows);
  const terms = [...names], cols = [...main];
  main.forEach((a, i) => {
    for (let j = 0; j < i; j++) {
      if (groups[i] === groups[j]) continue;
      terms.push(names[j] + '×' + names[i]);
      cols.push(a.map((v, k) => v * main[j][k]));
    }
  });
  const centered = cols.map(col => {
    const mean = col.reduce((a, b) => a + b) / col.length;
    const c = col.map(x => x - mean);
    const norm = Math.sqrt(dot(c, c));
    return norm < 1e-9 ? null : c.map(x => x / norm);
  });
  const aliases: string[] = [];
  centered.forEach((a, i) => {
    if (!a) return;
    for (let j = 0; j < i; j++) {
      const b = centered[j];
      if (!b) continue;
      const r = dot(a, b);
      if (Math.abs(r) > 1 - 1e-9) aliases.push(terms[j] + ' = ' + (r < 0 ? '−' : '') + terms[i]);
    }
  });
  const model = quadratic ? [...cols, ...main.map(c => c.map(v => v * v))] : main.slice();
  if (!mixture) model.unshift(rows.map(() => 1));
  const { rank, d, inverse } = information(transpose(model));
  const power = d && !mixture ? names.map((_, i) => {
    const shift = effect / Math.sqrt(inverse[i + 1][i + 1]);
    return normal(shift - 1.959963985) + normal(-shift - 1.959963985);
  }) : [];
  return { rank, p: model.length, d, aliases, power };
}
