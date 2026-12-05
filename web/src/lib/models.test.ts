import assert from 'node:assert/strict';
import {test} from 'node:test';
import {short, whyText} from './models.ts';

void test('short drops the provider', () => {
  assert.equal(short('Z.ai Coding/glm-5.3-flash'), 'glm-5.3-flash');
  assert.equal(short('claude-x'), 'claude-x');
});

void test('whyText names a switch and stays silent for content', () => {
  assert.equal(whyText({kind: 'content'}), null);
  assert.equal(whyText(null), null);
  const s = whyText({kind: 'switch', from: 'x/a', to: 'y/b'});
  assert.ok(s?.startsWith('model switch a → b:'));
});
