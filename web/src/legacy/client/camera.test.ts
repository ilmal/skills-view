import {strict as assert} from 'node:assert';
import {test} from 'node:test';
import {MAX_K, around, ensureVisible, fit, parseBox, zoomAt} from './camera.ts';

void test('parseBox accepts four finite numbers with positive size', () => {
  assert.deepEqual(parseBox('-40 -50 1180 900'), {x: -40, y: -50, w: 1180, h: 900});
  assert.equal(parseBox('1 2 3'), null);
  assert.equal(parseBox('0 0 0 10'), null);
  assert.equal(parseBox(undefined), null);
});

void test('fit centres the box', () => {
  const c = fit({x: 0, y: 0, w: 100, h: 100}, {w: 200, h: 200});
  assert.ok(Math.abs(c.x + 50 * c.k - 100) < 1e-9);
});

void test('zoomAt keeps the anchor point fixed and clamps', () => {
  const c = {x: 10, y: 20, k: 1};
  const z = zoomAt(c, 100, 100, 2);
  assert.ok(Math.abs((100 - z.x) / z.k - (100 - c.x) / c.k) < 1e-9);
  assert.equal(zoomAt(c, 0, 0, 1000).k, MAX_K);
});

void test('ensureVisible leaves a visible node alone', () => {
  const c = {x: 0, y: 0, k: 1};
  assert.deepEqual(ensureVisible(c, 300, 300, 5, {w: 1200, h: 800}, 40), c);
  assert.ok(ensureVisible(c, 1150, 300, 5, {w: 1200, h: 800}, 40).x < 0);
});

void test('around pads the points', () => {
  assert.equal(around([]), null);
  assert.deepEqual(around([{x: 0, y: 0}]), {x: -60, y: -60, w: 420, h: 120});
});
