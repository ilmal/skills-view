import assert from 'node:assert/strict';
import {test} from 'node:test';
import {validate} from './validate.ts';

const contract = {
  $defs: {
    Name: {type: 'string', 'x-brand': 'Name'},
    Count: {type: 'integer', minimum: 0, 'x-brand': 'Count'},
    Kind: {oneOf: [{const: 'a', type: 'string'}, {const: 'b', type: 'string'}]},
    Item: {
      type: 'object',
      properties: {name: {$ref: '#/$defs/Name'}, n: {$ref: '#/$defs/Count'}, kind: {$ref: '#/$defs/Kind'}, at: {anyOf: [{type: 'string'}, {type: 'null'}]}},
      required: ['name', 'n', 'kind', 'at'],
      additionalProperties: false
    }
  },
  roots: {Item: {$ref: '#/$defs/Item'}, Items: {type: 'array', items: {$ref: '#/$defs/Item'}}}
};

void test('accepts a conforming value', () => {
  assert.equal(validate(contract, 'Item', {name: 'x', n: 2, kind: 'a', at: null}), null);
  assert.equal(validate(contract, 'Items', [{name: 'x', n: 0, kind: 'b', at: 't'}]), null);
});

void test('reports the first mismatch with its path', () => {
  assert.equal(validate(contract, 'Item', {name: 'x', n: -1, kind: 'a', at: null}), 'Item.n: below 0');
  assert.equal(validate(contract, 'Item', {name: 'x', n: 1.5, kind: 'a', at: null}), 'Item.n: expected integer');
  assert.equal(validate(contract, 'Item', {name: 'x', n: 1, kind: 'c', at: null}), 'Item.kind: expected "a"');
  assert.equal(validate(contract, 'Item', {name: 'x', n: 1, kind: 'a'}), 'Item.at: missing');
  assert.equal(validate(contract, 'Item', {name: 'x', n: 1, kind: 'a', at: null, extra: 1}), 'Item.extra: unknown field');
  assert.equal(validate(contract, 'Items', [{name: 3, n: 1, kind: 'a', at: null}]), 'Items[0].name: expected string');
  assert.equal(validate(contract, 'Nope', {}), 'unknown root Nope');
});
