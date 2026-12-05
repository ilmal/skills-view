// Runtime validation against the contract generated from the Rust types.
// Interprets the JSON Schema subset schemars emits: $ref, const, enum,
// oneOf/anyOf, type (single or list), properties/required/
// additionalProperties, items/prefixItems, minimum, and x-brand. Returns the
// first mismatch as a path, or null when the value conforms.

type Json = null | boolean | number | string | readonly Json[] | {readonly [k: string]: Json};

function isRecord(v: unknown): v is Readonly<Record<string, unknown>> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function field(o: unknown, k: string): unknown {
  return isRecord(o) ? o[k] : undefined;
}

function list(o: unknown): readonly unknown[] {
  return Array.isArray(o) ? o : [];
}

function typeOk(t: unknown, v: unknown): boolean {
  switch (t) {
    case 'string':
      return typeof v === 'string';
    case 'integer':
      return typeof v === 'number' && Number.isInteger(v);
    case 'number':
      return typeof v === 'number' && Number.isFinite(v);
    case 'boolean':
      return typeof v === 'boolean';
    case 'null':
      return v === null;
    case 'array':
      return Array.isArray(v);
    case 'object':
      return isRecord(v);
    default:
      return false;
  }
}

function equal(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

function check(defs: unknown, schema: unknown, v: unknown, path: string, depth: number): string | null {
  if (depth > 64) return `${path}: schema too deep`;
  if (schema === true || (isRecord(schema) && Object.keys(schema).length === 0)) return null;
  if (schema === false || !isRecord(schema)) return `${path}: not allowed`;
  const ref = schema['$ref'];
  if (typeof ref === 'string') {
    const name = ref.split('/').pop() ?? '';
    const target = field(defs, name);
    if (target === undefined) return `${path}: unknown type ${name}`;
    return check(defs, target, v, path, depth + 1);
  }
  if ('const' in schema && !equal(schema['const'], v)) return `${path}: expected ${JSON.stringify(schema['const'])}`;
  const en = schema['enum'];
  if (Array.isArray(en) && !en.some((e) => equal(e, v))) return `${path}: not one of ${JSON.stringify(en)}`;
  for (const k of ['oneOf', 'anyOf']) {
    const alts = schema[k];
    if (Array.isArray(alts)) {
      const errs = alts.map((a) => check(defs, a, v, path, depth + 1));
      const ok = errs.filter((e) => e === null).length;
      if (k === 'oneOf' ? ok !== 1 : ok === 0) return errs.find((e) => e !== null) ?? `${path}: ambiguous`;
    }
  }
  const t = schema['type'];
  if (t !== undefined) {
    const types = Array.isArray(t) ? t : [t];
    if (!types.some((x) => typeOk(x, v))) return `${path}: expected ${types.join(' or ')}`;
  }
  const min = schema['minimum'];
  if (typeof min === 'number' && typeof v === 'number' && v < min) return `${path}: below ${String(min)}`;
  if (Array.isArray(v)) {
    const prefix = schema['prefixItems'];
    if (Array.isArray(prefix)) {
      if (v.length !== prefix.length) return `${path}: expected ${String(prefix.length)} items`;
      for (const [i, s] of prefix.entries()) {
        const e = check(defs, s, v[i], `${path}[${String(i)}]`, depth + 1);
        if (e !== null) return e;
      }
    } else if (schema['items'] !== undefined) {
      for (const [i, x] of v.entries()) {
        const e = check(defs, schema['items'], x, `${path}[${String(i)}]`, depth + 1);
        if (e !== null) return e;
      }
    }
  }
  if (isRecord(v)) {
    const props = isRecord(schema['properties']) ? schema['properties'] : {};
    for (const r of list(schema['required'])) {
      if (typeof r === 'string' && !(r in v)) return `${path}.${r}: missing`;
    }
    const extra = schema['additionalProperties'];
    for (const [k, x] of Object.entries(v)) {
      const s = props[k];
      if (s !== undefined) {
        const e = check(defs, s, x, `${path}.${k}`, depth + 1);
        if (e !== null) return e;
      } else if (extra === false) {
        return `${path}.${k}: unknown field`;
      } else if (extra !== undefined && extra !== true) {
        const e = check(defs, extra, x, `${path}.${k}`, depth + 1);
        if (e !== null) return e;
      }
    }
  }
  return null;
}

/** First mismatch between `v` and the contract's root type `name`, or null. */
export function validate(contract: unknown, name: string, v: unknown): string | null {
  const root = field(field(contract, 'roots'), name);
  if (root === undefined) return `unknown root ${name}`;
  return check(field(contract, '$defs'), root, v, name, 0);
}

export type {Json};
