import assert from 'node:assert/strict';
import test from 'node:test';
import { defaults, generate, type Method } from '../src/doe/design';

const make = (method: Method, options: Partial<typeof defaults> = {}) => generate({ ...defaults, random: false, method, ...options });
const factors = (k: number) => Array.from({ length: k }, (_, i) => 'X' + i + ': -1,1').join('\n');
const close = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-6, a + ' vs ' + b);

test('factorial ordering, mixed levels, blank response and known-sigma power', () => {
  const d = make('full', { factors: 'A: 10,20\nB: X,Y,Z' });
  assert.deepEqual(d.rows.map(r => r.slice(3)), [[10, 'X', null], [10, 'Y', null], [10, 'Z', null], [20, 'X', null], [20, 'Y', null], [20, 'Z', null]]);
  assert.equal(d.columnTypes[4], 'VARCHAR');
  assert.equal(d.stats.rank, 4);
  close(make('full').stats.d, 1);
  close(make('full').stats.power[0], 0.8074304);
});
test('catalog generator C=AB, aliases and foldover', () => {
  const d = make('fraction');
  assert.deepEqual(d.rows.map(r => r.slice(3, -1)), [[-1, -1, 1], [-1, 1, -1], [1, -1, -1], [1, 1, 1]]);
  assert.equal(d.stats.aliases.length, 3);
  assert.equal(make('fraction', { fold: true }).stats.aliases.length, 0);
  for (let k = 3; k <= 12; k++) for (const small of [true, false]) {
    close(make('fraction', { factors: factors(k), small }).stats.d, 1);
  }
});
test('screening columns orthogonal to each other and quadratic terms', () => {
  for (let k = 3; k <= 12; k++) {
    const x = make('dsd', { factors: factors(k) }).rows.map(r => r.slice(3, -1) as number[]);
    assert.equal(x.length, k <= 6 ? 13 : k <= 8 ? 17 : 25);
    for (let i = 0; i < k; i++) for (let j = 0; j < k; j++) {
      if (i !== j) assert.equal(x.reduce((s, r) => s + r[i] * r[j], 0), 0);
      for (let h = 0; h < k; h++) assert.equal(x.reduce((s, r) => s + r[i] * r[j] * r[h], 0), 0);
    }
  }
});
test('surface counts, CCD alpha and full quadratic rank', () => {
  close(make('ccd').rows[8][3] as number, -Math.pow(8, .25));
  for (const [k, count] of [[3, 12], [4, 24], [5, 40], [6, 48], [7, 56]]) {
    const d = make('bb', { factors: factors(k), centers: 3 });
    assert.equal(d.rows.length, count + 3);
    assert.equal(d.stats.rank, d.stats.p);
  }
});
test('simplex lattice and OFAT', () => {
  const d = make('mix', { runs: 3 });
  assert.equal(d.rows.length, 10);
  d.rows.forEach(r => close((r.slice(3, -1) as number[]).reduce((a, b) => a + b), 1));
  assert.equal(make('ofat').rows.length, 7);
});
test('optimal exchange and nominal coding', () => {
  close(make('optimal', { runs: 4 }).stats.d, 1);
  const d = make('optimal', { runs: 5, factors: 'A: X,Y,Z\nB: 1,2' });
  assert.equal(d.stats.rank, 4);
  assert.equal(new Set(d.rows.map(r => r[3])).size, 3);
});
test('complete blocks, whole plots and crossed noise', () => {
  const b = make('blocked', { random: true, reps: 2 });
  assert.equal(new Set(b.rows.slice(0, 8).map(r => r.slice(3).join())).size, 8);
  const s = make('split', { random: true, reps: 2 });
  assert.equal(s.stats.power.length, 0);
  for (let i = 1; i <= 4; i++) assert.equal(new Set(s.rows.filter(r => r[3] === i).map(r => r[4])).size, 1);
  const t = make('taguchi', { factors: factors(7) });
  assert.equal(t.rows.length, 16);
  close(t.stats.d, 1);
});
test('seeded Latin hypercube occupies each stratum once', () => {
  const d = make('lhs', { random: true });
  assert.deepEqual(d, make('lhs', { random: true }));
  for (let j = 3; j <= 5; j++) assert.equal(new Set(d.rows.map(r => Math.floor((Number(r[j]) + 1) * 4))).size, 8);
});
test('reject invalid inputs before generation', () => {
  for (const f of ['X: 1,2\nx: 0,1', 'Y: 0,1\nB: 1,2', 'A: 1,\nB: 2,3', 'A: 1,1\nB: 2,3']) assert.throws(() => make('full', { factors: f }));
  assert.throws(() => make('optimal', { runs: 3 }));
  assert.throws(() => make('full', { factors: factors(12), reps: 2 }));
});
test('resolution IV full foldover is redundant while single-factor foldover adds information', () => {
  const config = { factors: factors(4), fold: true };
  const d = make('fraction', config);
  assert.equal(d.resolution, 4);
  assert.equal(d.repeated, true);
  const augmented = make('fraction', { ...config, firstOnly: true });
  assert.equal(augmented.repeated, false);
  assert.equal(augmented.stats.aliases.length, 0);
});
