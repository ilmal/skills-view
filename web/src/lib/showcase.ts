// Which skills baby mode may show.
import {createResource} from 'solid-js';
import {source} from './api.ts';

const [skills] = createResource(() => source.skills());

/** Names on the showcase allow-list (empty until loaded). */
export function showcase(): ReadonlySet<string> {
  return new Set((skills()?.skills ?? []).filter((s) => s.visibility === 'public').map((s) => s.name));
}

/** All skills (undefined until loaded). */
export {skills};
