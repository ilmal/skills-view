import assert from 'node:assert/strict';
import {test} from 'node:test';
import {dur, tok} from './fmt.ts';
import {linear, ticks} from './scale.ts';

void test('linear maps and inverts', () => {
  const s = linear([0, 10], [0, 100]);
  assert.equal(s(5), 50);
  assert.equal(s.invert(25), 2.5);
});

void test('ticks are round and cover the range', () => {
  assert.deepEqual(ticks(0, 100, 4), [0, 25, 50, 75, 100]);
  assert.deepEqual(ticks(0, 930_000, 4), [0, 250_000, 500_000, 750_000]);
});

void test('formats', () => {
  assert.equal(tok(12_400), '12.4k');
  assert.equal(tok(1_250_000), '1.25M');
  assert.equal(dur(65_000), '1m 05s');
});
