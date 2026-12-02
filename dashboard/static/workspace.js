{
'use strict';
document.body.classList.add('v6');
const SNAP = window.__SNAP || {};
const META = SNAP['/api/meta'] || {};
const CTX = SNAP['/api/context'] || { entries: [], budget_tokens: 2000, count: 0, total_tokens_est: 0, dropped_if_enforced: [] };
const USE = SNAP['/api/usage'] || { total: 0, hosts: [] };
/* baby mode: ON by default, B toggles (stored per browser). Showcase whitelist only; convenience, not security. */
let BABY = true;
try { BABY = localStorage.getItem('skills-baby') !== 'off'; } catch (e) { /* storage blocked */ }
const TOTAL = ((SNAP['/api/skills'] || {}).skills || []).length;
const ALL = ((SNAP['/api/skills'] || {}).skills || []).filter((s) => !BABY || s.visibility === 'public');

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const fmt = (n) => Number(n || 0).toLocaleString('en-US');
const k1 = (n) => (n >= 1000 ? (n / 1000).toFixed(1) + 'k' : fmt(n));
const RULE = 500;
const dtf = (d) => (d >= 60 ? `+${Math.floor(d / 60)}m${String(d % 60).padStart(2, '0')}s` : `+${d}s`);
const ROOT = '~/.claude/skills';

/* ---------- what each entry IS: an executable skill, or knowledge ---------- */
const TYPES = {
  skill: { label: 'Skill', plural: 'Skills', blurb: 'A task you ask for. Claude executes the procedure end to end.', exec: true },
  runbook: { label: 'Runbook', plural: 'Runbooks', blurb: 'Step-by-step diagnosis for a known ticket shape.' },
  gotcha: { label: 'Gotchas', plural: 'Gotchas', blurb: 'Project-specific traps to know before touching code or data.' },
  guide: { label: 'Guide', plural: 'Guides', blurb: 'Cross-project practice: how to do a kind of work well.' },
  map: { label: 'System map', plural: 'System maps', blurb: 'How a system, machine or repo is wired and operated.' },
  reference: { label: 'Reference', plural: 'References', blurb: 'A domain knowledge base to look things up in.' },
  unset: { label: 'Unclassified', plural: 'Unclassified', blurb: 'No kind: in its SKILL.md frontmatter yet, so this view does not guess.' },
};
const TORDER = ['skill', 'runbook', 'gotcha', 'guide', 'map', 'reference', 'unset'];
const TVAR = { skill: '--t-skill', runbook: '--t-run', gotcha: '--t-got', guide: '--t-gd', map: '--t-map', reference: '--t-ref', unset: '--t-un' };
const tcol = (t) => `var(${TVAR[t]})`;
/* type comes only from the SKILL.md `kind:` frontmatter field; nothing is inferred */
const isKb = (t) => t !== 'skill' && t !== 'unset';

/* ---------- derived ---------- */
const tokOf = Object.fromEntries(CTX.entries.map((e) => [e.name, e.tokens_est]));
const names = new Set(ALL.map((s) => s.name));
ALL.forEach((s) => {
  s.type = s.kind && TYPES[s.kind] && s.kind !== 'unset' ? s.kind : 'unset';
  s.typeSrc = s.type === 'unset' ? 'no kind: yet' : 'frontmatter';
  /* only always-on descriptions sit in the listing; library entries cost 0 until read */
  s.tok = s.tier === 'always-on' ? (tokOf[s.name] ?? Math.round(s.desc_chars / 4)) : 0;
  const wiki = [...s.description.matchAll(/\[\[([^\]]+)\]\]/g)].map((m) => m[1]);
  s.out = [...new Set([...s.xrefs, ...wiki])].filter((x) => names.has(x) && x !== s.name);
  s.trig = [...new Set([...s.description.matchAll(/"([^"]{3,80})"/g)].map((m) => m[1]))];
  s.hay = (s.name.replace(/-/g, ' ') + ' ' + s.description).toLowerCase();
  s.mines = [];
  s.checks = [];
  if (s.lines > RULE) s.checks.push(`Body is ${fmt(s.lines)} lines, ${(s.lines / RULE).toFixed(1)}× the ${RULE}-line rule: move depth into references/`);
  if (!/[.!?)"'`]\s*$/.test(s.description.trim())) s.checks.push('Description looks cut off mid-sentence, so the listing shows an incomplete trigger');
  if (s.tok > 250) s.checks.push(`Description costs ~${s.tok} tok every session; trim it to what triggers the match`);
});
const byName = Object.fromEntries(ALL.map((s) => [s.name, s]));
ALL.forEach((s) => { s.in = ALL.filter((o) => o.out.includes(s.name)).map((o) => o.name); });
const areaN = {};
ALL.forEach((s) => { areaN[s.domain] = (areaN[s.domain] || 0) + 1; });
const AREAS = Object.keys(areaN).sort((a, b) => areaN[b] - areaN[a] || a.localeCompare(b));
const typeN = Object.fromEntries(TORDER.map((t) => [t, ALL.filter((s) => s.type === t).length]));
const kbN = ALL.filter((s) => isKb(s.type)).length;
const overRule = ALL.filter((s) => s.lines > RULE);
const pubTok = ALL.reduce((a, s) => a + s.tok, 0);
const refTotal = ALL.reduce((a, s) => a + s.references.length, 0);
const linkPairs = ALL.reduce((a, s) => a + s.out.length, 0);
const ratio = CTX.budget_tokens ? CTX.total_tokens_est / CTX.budget_tokens : 0;
const dropped = new Set(CTX.dropped_if_enforced);
const snapDate = (META.generated_at || '').slice(0, 10);

/* ---------- traces: real sessions from /api/traces (Claude Code transcripts). No examples. ---------- */
const REAL = ((SNAP['/api/traces'] || {}).traces || []);
const EXAMPLES = [];
const TRACES = (REAL.length ? REAL : EXAMPLES).filter((t) => (t.events || []).every((e) => !e.node || names.has(e.node) || e.type === 'listing'));
const SAMPLE = false;
if (BABY) TRACES.forEach((t) => { t.task = `session ${t.id} (prompt hidden in baby mode)`; });
const EVT = { invoke: 'Invoked (Skill tool)', listing: 'Listing loaded', match: 'Matched', read: 'Read', ref: 'Read reference', follow: 'Followed link', landmine: 'Landmine surfaced', miss: 'Wrong turn', done: 'Done' };
function traceStats(t) {
  const nodes = new Set(), reads = [], refs = [];
  let mines = 0, miss = 0;
  t.events.forEach((e) => {
    if (e.node && e.type !== 'listing') nodes.add(e.node);
    if (e.type === 'read' || e.type === 'invoke') reads.push(e.node);
    if (e.type === 'ref') refs.push(e.node + '/' + e.file);
    if (e.type === 'landmine') mines++;
    if (e.type === 'miss') miss++;
  });
  const first = t.events.find((e) => e.node);
  const inv = t.events.filter((e) => e.type === 'invoke').length;
  return { inv, nodes, reads, refs, mines, miss, entry: first ? first.node : null, secs: t.events.length ? t.events[t.events.length - 1].dt : 0 };
}
const TSTATS = TRACES.map(traceStats);
const heat = {};
TSTATS.forEach((st) => st.nodes.forEach((n) => { heat[n] = (heat[n] || 0) + 1; }));

/* ---------- state ---------- */
const S = { view: 'map', sel: null, group: 'type', layout: 'tree', links: true, refs: true, heat: false, show: new Set(TORDER), mapq: '', collapsed: new Set(), trace: 0, step: 999, isort: 'type', idir: 1, exq: '', mineq: '', mk: 'all', exOpen: {} };
try { const m = JSON.parse(localStorage.getItem('skills-v7') || '{}'); if (byName[m.sel]) S.sel = m.sel; if (m.group) S.group = m.group; if (m.layout === 'radial') S.layout = 'radial'; } catch (e) { /* storage blocked */ }
const save = () => { try { localStorage.setItem('skills-v7', JSON.stringify({ sel: S.sel, group: S.group, layout: S.layout })); } catch (e) { /* ignore */ } };
const VIEWS = ['map', 'traces', 'context', 'inventory'];
let timer = null;

/* ---------- glyphs, icons, logo ---------- */
const LOGO = '<svg viewBox="0 0 32 32" width="22" height="22" aria-hidden="true"><rect width="32" height="32" rx="7" fill="#0f0f0f" stroke="#3c3c3c"/><g fill="none" stroke="#6e7681" stroke-width="1.6" stroke-linecap="round"><path d="M8 16C14 16 13 7 20 7"/><path d="M8 16C14 16 14 13 20 13"/><path d="M8 16C14 16 14 19 20 19"/><path d="M8 16C14 16 13 25 20 25"/></g><circle cx="8" cy="16" r="3.4" fill="#e6e6e6"/><rect x="19" y="4.2" width="5.6" height="5.6" rx="1.2" fill="#3794ff"/><circle cx="22" cy="13" r="2.9" fill="#3fae96"/><circle cx="22" cy="19" r="2.9" fill="#c99a1c"/><circle cx="22" cy="25" r="2.9" fill="#b180d7"/></svg>';
const ICON = {
  files: '<svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><path d="M2 3.5h4l1.5 1.5H14v7.5H2z"/></svg>',
  panel: '<svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><rect x="2" y="2.5" width="12" height="11" rx="1"/><path d="M10 2.5v11"/></svg>',
};
const glyph = (t, size) => `<i class="gl ${t === 'skill' ? 'sq' : 'ci'}" style="background:${tcol(t)};${size ? `width:${size}px;height:${size}px` : ''}"></i>`;
const typeTag = (s) => `<span class="tt ${s.type}">${glyph(s.type)}${TYPES[s.type].label}</span>`;

/* ---------- tree (SVG) ---------- */
function groupsOf(list) {
  if (S.group === 'type') return TORDER.filter((t) => list.some((s) => s.type === t)).map((t) => ({ key: t, label: TYPES[t].plural, color: tcol(t), items: list.filter((s) => s.type === t) }));
  return AREAS.filter((a) => list.some((s) => s.domain === a)).map((a) => ({ key: a, label: a, color: 'var(--ink2)', items: list.filter((s) => s.domain === a) }));
}
function treeSvg(box, hi, opt) {
  opt = opt || {};
  if (opt.only && !hi) { box.innerHTML = '<p class="ph2">Nothing to draw yet.</p>'; return; }
  let list = ALL.filter((s) => S.show.has(s.type) || opt.only);
  if (opt.only) list = list.filter((s) => hi.all.has(s.name));
  const groups = groupsOf(list).map((g) => ({ ...g, items: [...g.items].sort((a, b) => a.name.localeCompare(b.name)) }));
  const rowH = opt.only ? 26 : 22, top = 34, W0 = box.clientWidth;
  const W = Math.max(W0, opt.only ? 700 : 920);
  const xR = 16, xA = opt.only ? 150 : 160, xS = opt.only ? 300 : 320 + Math.max(0, (W - 920) * 0.22), xF = W - (opt.only ? 230 : 250);
  const rows = [], sy = {}, gy = {};
  groups.forEach((g, gi) => {
    if (opt.only && gi) rows.push({ spacer: true });
    if (S.collapsed.has(g.key) && !opt.only) { rows.push({ g, collapsed: true }); return; }
    g.items.forEach((s) => {
      const files = S.refs || opt.only ? s.references.filter((f) => !opt.only || hi.files.has(s.name + '/' + f)) : [];
      const start = rows.length;
      if (files.length) files.forEach((f) => rows.push({ s, f })); else rows.push({ s, f: null });
      sy[s.name] = top + ((start + rows.length - 1) / 2) * rowH + rowH / 2;
    });
  });
  rows.forEach((r, i) => { r.y = top + i * rowH + rowH / 2; if (r.collapsed) gy[r.g.key] = r.y; });
  groups.forEach((g) => { if (gy[g.key] === undefined) { const ys = g.items.map((s) => sy[s.name]); gy[g.key] = (Math.min(...ys) + Math.max(...ys)) / 2; } });
  const gys = Object.values(gy), ry = gys.length ? (Math.min(...gys) + Math.max(...gys)) / 2 : top;
  const H = top + rows.length * rowH + 24;
  const on = (n) => !hi || hi.all.has(n);
  const dim = (n) => (on(n) ? '' : 'dimmed');
  const cv = (x1, y1, x2, y2) => `M${x1},${y1} C${(x1 + x2) / 2},${y1} ${(x1 + x2) / 2},${y2} ${x2},${y2}`;
  const lw = (s) => s.name.length * 7.6 + 84;
  const hot = (n) => (hi && hi.path && hi.path.has(n));
  let g = '';
  groups.forEach((gr) => { g += `<path d="${cv(xR, ry, xA, gy[gr.key])}" fill="none" stroke="var(--ln)" stroke-width="1.5"/>`; });
  groups.forEach((gr) => {
    if (S.collapsed.has(gr.key) && !opt.only) return;
    gr.items.forEach((s) => { g += `<path d="${cv(xA, gy[gr.key], xS, sy[s.name])}" fill="none" stroke="${hot(s.name) ? 'var(--acc2)' : 'var(--ln)'}" stroke-width="${hot(s.name) ? 2 : 1.3}" class="${dim(s.name)}"/>`; });
  });
  rows.filter((r) => r.f).forEach((r) => {
    const x1 = Math.min(xS + lw(r.s), xF - 40), lit = hi && hi.files && hi.files.has(r.s.name + '/' + r.f);
    g += `<path d="${cv(x1, sy[r.s.name], xF - 8, r.y)}" fill="none" stroke="${lit ? 'var(--acc2)' : 'var(--ln)'}" stroke-width="${lit ? 2 : 1.2}" class="${dim(r.s.name)}"/>`;
    g += `<g class="${dim(r.s.name)}"><circle cx="${xF - 4}" cy="${r.y}" r="3" fill="${lit ? 'var(--acc2)' : 'var(--ink3)'}"/><text x="${xF + 4}" y="${r.y + 4}" class="sm" style="${lit ? 'fill:var(--acc2)' : ''}">references/${esc(r.f)}</text>${hi && hi.order && hi.order[r.s.name + '/' + r.f] ? badge(xF + 14 + (r.f.length + 11) * 6.7, r.y, hi.order[r.s.name + '/' + r.f]) : ''}</g>`;
  });
  const visible = (n) => sy[n] !== undefined;
  if (S.links || opt.only) list.forEach((s) => s.out.forEach((o) => {
    if (!visible(s.name) || !visible(o)) return;
    const y1 = sy[s.name], y2 = sy[o], b = Math.min(110, 18 + Math.abs(y2 - y1) * 0.35);
    const lit = hi && hi.linkEdges && hi.linkEdges.has(s.name + '>' + o);
    if (opt.only && !lit) return;
    g += `<path d="M${xS - 7},${y1} C${xS - b},${y1} ${xS - b},${y2} ${xS - 8},${y2}" fill="none" stroke="var(--acc2)" stroke-width="${lit ? 2 : 1.2}" stroke-dasharray="${lit ? '' : '4 3'}" opacity="${hi && !lit ? 0.12 : lit ? 1 : 0.55}" marker-end="url(#ah)"/>`;
  }));
  g += `<circle cx="${xR}" cy="${ry}" r="6" fill="var(--ink2)"/><text x="${xR - 4}" y="16" class="ar">${ROOT}</text><path d="M${xR},22 L${xR},${ry - 7}" stroke="var(--ln)" stroke-dasharray="2 3"/>`;
  groups.forEach((gr) => {
    const col = S.collapsed.has(gr.key) && !opt.only;
    const lwG = (gr.label.length + 4) * 7.5;
    g += `<g class="gn" data-g="${esc(gr.key)}" tabindex="0" role="button" aria-label="${col ? 'Expand' : 'Collapse'} ${esc(gr.label)}"><rect x="${xA - lwG / 2}" y="${gy[gr.key] - 28}" width="${col ? lwG / 2 + 200 : lwG}" height="40" fill="transparent"/><circle cx="${xA}" cy="${gy[gr.key]}" r="${col ? 8 : 6}" fill="${gr.color}" stroke="var(--bg)" stroke-width="2"/>${col ? `<text x="${xA}" y="${gy[gr.key] + 4}" text-anchor="middle" class="sm" style="fill:var(--bg);font-weight:600">+</text>` : ''}<text x="${xA}" y="${gy[gr.key] - 13}" text-anchor="middle" class="ar">${esc(gr.label)} ${gr.items.length}</text>${col ? `<text x="${xA + 16}" y="${gy[gr.key] + 4}" class="sm">collapsed, click to open</text>` : ''}</g>`;
  });
  list.forEach((s) => {
    if (!visible(s.name)) return;
    const y = sy[s.name], r = 4 + Math.sqrt(s.lines) / 10, sel = S.sel === s.name, lit = hot(s.name);
    const hv = S.heat && !opt.only ? heat[s.name] || 0 : 0;
    const shape = s.type === 'skill' ? `<rect x="${xS - r}" y="${y - r}" width="${2 * r}" height="${2 * r}" rx="2"` : `<circle cx="${xS}" cy="${y}" r="${r}"`;
    const missed = hi && hi.miss && hi.miss.has(s.name), skim = hi && hi.read && !hi.read.has(s.name) && hi.all.has(s.name);
    g += `<g class="nd ${dim(s.name)}" data-n="${esc(s.name)}" tabindex="0" role="button" aria-label="${esc(s.name)}">
      <rect x="${xS - 12}" y="${y - 11}" width="${lw(s) + 6}" height="22" fill="${sel ? 'var(--accs)' : 'transparent'}" rx="3"/>
      ${hv ? `<circle cx="${xS}" cy="${y}" r="${r + 4 + hv * 2}" fill="var(--acc2)" opacity=".18"/>` : ''}
      ${shape} fill="${skim ? 'var(--bg)' : tcol(s.type)}" stroke="${missed ? 'var(--warn)' : skim ? tcol(s.type) : s.lines > RULE ? 'var(--warn)' : lit ? 'var(--acc2)' : 'var(--bg)'}" stroke-width="${s.lines > RULE || lit || skim || missed ? 2 : 1.5}" ${missed ? 'stroke-dasharray="3 2"' : ''}/>
      <text x="${xS + 14}" y="${y + 4}" style="${lit || sel ? 'fill:#fff' : ''}">${esc(s.name)}</text>
      <text x="${xS + 14 + s.name.length * 7.6 + 8}" y="${y + 4}" class="sm">${s.mines.length ? `<tspan style="fill:var(--t-got)">▲${s.mines.length}</tspan> ` : ''}<tspan style="${s.lines > RULE ? 'fill:var(--warn)' : ''}">${k1(s.lines)} ln</tspan>${hv ? ` <tspan style="fill:var(--acc2)">×${hv}</tspan>` : ''}${missed ? ' <tspan style="fill:var(--warn)">wrong turn</tspan>' : skim ? ' <tspan style="fill:var(--ink3)">description only</tspan>' : ''}</text>
      ${hi && hi.order && hi.order[s.name] ? badge(xS - 22, y, hi.order[s.name]) : ''}</g>`;
  });
  box.innerHTML = `<svg width="${W}" height="${H}" role="img" aria-label="Knowledge tree"><defs><marker id="ah" viewBox="0 0 8 8" refX="6" refY="4" markerWidth="6" markerHeight="6" orient="auto"><path d="M0,0 L8,4 L0,8 z" fill="var(--acc2)"/></marker></defs>${g}</svg>`;
  box.querySelectorAll('.nd').forEach((el) => {
    const s = byName[el.dataset.n];
    el.onclick = () => select(s.name, true);
    el.onkeydown = (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); select(s.name, true); } };
    el.onmousemove = (e) => tip(`<b>${esc(s.name)}</b> · ${TYPES[s.type].label}<br>${fmt(s.lines)} lines · ~${s.tok} tok · ${s.references.length} refs${heat[s.name] ? ` · in ${heat[s.name]} trace${heat[s.name] > 1 ? 's' : ''}` : ''}`, e.clientX, e.clientY);
    el.onmouseleave = () => tip('');
  });
  box.querySelectorAll('.gn').forEach((el) => {
    const tog = () => { if (opt.only) return; const k = el.dataset.g; if (S.collapsed.has(k)) S.collapsed.delete(k); else S.collapsed.add(k); treeSvg(box, hi, opt); const nx = box.querySelector(`.gn[data-g="${CSS.escape(k)}"]`); if (nx) nx.focus({ preventScroll: true }); };
    el.onclick = tog;
    el.onkeydown = (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); tog(); } };
  });
}
const badge = (x, y, n) => `<g><circle cx="${x}" cy="${y}" r="8" fill="var(--acc)"/><text x="${x}" y="${y + 3.5}" text-anchor="middle" style="fill:#fff;font-size:10px;font-weight:600">${n}</text></g>`;
function hiFor(s) {
  if (!s) return null;
  return { all: new Set([s.name, ...s.out, ...s.in]), path: new Set([s.name]), files: new Set(s.references.map((f) => s.name + '/' + f)), linkEdges: new Set([...s.out.map((o) => s.name + '>' + o), ...s.in.map((i) => i + '>' + s.name)]) };
}
function hiSearch(q) {
  q = q.trim().toLowerCase();
  if (!q) return null;
  const m = ALL.filter((s) => s.hay.includes(q) || s.references.some((f) => f.toLowerCase().includes(q)));
  return { all: new Set(m.map((s) => s.name)), path: new Set(m.map((s) => s.name)), files: new Set(m.flatMap((s) => s.references.filter((f) => f.toLowerCase().includes(q)).map((f) => s.name + '/' + f))), linkEdges: new Set() };
}
function hiTrace(t, upto) {
  const h = { all: new Set(), path: new Set(), files: new Set(), linkEdges: new Set(), order: {}, read: new Set(), miss: new Set() };
  let n = 0;
  t.events.slice(0, upto + 1).forEach((e) => {
    if (!e.node) return;
    h.all.add(e.node);
    if (e.type === 'read' || e.type === 'match' || e.type === 'invoke') h.path.add(e.node);
    if (e.type === 'read' || e.type === 'ref' || e.type === 'invoke') h.read.add(e.node);
    if (e.type === 'miss') h.miss.add(e.node);
    if (e.type === 'ref') { const k = e.node + '/' + e.file; h.files.add(k); if (!h.order[k]) h.order[k] = ++n; }
    else if (!h.order[e.node] && e.type !== 'landmine' && e.type !== 'miss') h.order[e.node] = ++n;
    if (e.type === 'follow' && e.from) { h.linkEdges.add(e.from + '>' + e.node); h.linkEdges.add(e.node + '>' + e.from); h.all.add(e.from); }
  });
  return h;
}
let ro = null;
function mount(box, draw) {
  if (ro) ro.disconnect();
  let lastW = 0;
  ro = new ResizeObserver(() => { if (Math.abs(box.clientWidth - lastW) > 2) { lastW = box.clientWidth; draw(); } });
  ro.observe(box);
}

/* ---------- view: map ---------- */
const head = (crumb, h1, p, figs) => `<div class="edh"><div><div class="crumbs">${crumb}</div><h1>${h1}</h1>${p ? `<p>${p}</p>` : ''}</div><div class="figs">${(figs || []).map(([n, l, c]) => `<div class="fg"><div class="n ${c || ''}">${n}</div><div class="l">${l}</div></div>`).join('')}</div></div>`;
/* ---------- view: map (full-screen canvas: pan, zoom, minimap) ---------- */
const CAM = { x: 0, y: 0, k: 1, fitted: false };
let MAP = null, mapHover = null;
function mapHi() { return S.mapq ? hiSearch(S.mapq) : hiFor(byName[S.sel]); }
const lblW = (t) => t.length * 7.6;
function layoutMap() {
  const list = ALL.filter((s) => S.show.has(s.type));
  const groups = groupsOf(list).map((g) => ({ ...g, items: [...g.items].sort((a, b) => a.name.localeCompare(b.name)) }));
  const leaves = [];
  groups.forEach((g, gi) => {
    if (gi) leaves.push({ gap: true });
    if (S.collapsed.has(g.key)) { leaves.push({ g, col: true }); return; }
    g.items.forEach((s) => { const fs = S.refs ? s.references : []; if (fs.length) fs.forEach((f) => leaves.push({ s, f, g })); else leaves.push({ s, f: null, g }); });
  });
  const P = {}, R = S.layout === 'radial';
  const N = leaves.length, rowH = 26;
  const rG = 150, rE = Math.max(330, N * 9), rF = rE + 330;
  const pos = (i, lvl) => {
    if (!R) return { x: [0, 190, 400, 870][lvl], y: i * rowH };
    const a = (i / N) * 2 * Math.PI - Math.PI / 2, r = [0, rG, rE, rF][lvl];
    return { x: r * Math.cos(a), y: r * Math.sin(a), a, r };
  };
  const avg = (ids, lvl) => {
    const ps = ids.map((id) => P[id]);
    if (!R) return { x: [0, 190, 400][lvl], y: (Math.min(...ps.map((p) => p.y)) + Math.max(...ps.map((p) => p.y))) / 2 };
    let sx = 0, sy = 0; ps.forEach((p) => { sx += Math.cos(p.a); sy += Math.sin(p.a); });
    const a = Math.atan2(sy, sx), r = [0, rG, rE][lvl];
    return { x: r * Math.cos(a), y: r * Math.sin(a), a, r };
  };
  const ents = {};
  leaves.forEach((l, i) => {
    if (l.gap) return;
    if (l.col) { P['g:' + l.g.key] = pos(i, 1); return; }
    if (l.f) { P['f:' + l.s.name + '/' + l.f] = pos(i, 3); (ents[l.s.name] = ents[l.s.name] || []).push('f:' + l.s.name + '/' + l.f); }
    else P['e:' + l.s.name] = pos(i, 2);
  });
  Object.entries(ents).forEach(([n, ids]) => { const ix = ids.map((id) => leaves.findIndex((l) => l.f && 'f:' + l.s.name + '/' + l.f === id)); P['e:' + n] = R ? avg(ids, 2) : { x: 400, y: ((Math.min(...ix) + Math.max(...ix)) / 2) * rowH }; });
  groups.forEach((g) => { if (!P['g:' + g.key]) P['g:' + g.key] = avg(g.items.map((s) => 'e:' + s.name), 1); });
  P.root = R ? { x: 0, y: 0, a: 0, r: 0 } : avg(groups.map((g) => 'g:' + g.key), 0);
  if (!R) P.root.x = 0;
  const ys = Object.values(P).map((p) => p.y);
  const bbox = R ? { x: -rF - 300, y: -rF - 300, w: 2 * rF + 600, h: 2 * rF + 600 } : { x: -40, y: Math.min(...ys) - 50, w: S.refs ? 1180 : 820, h: Math.max(...ys) - Math.min(...ys) + 100 };
  return { list, groups, leaves, P, R, bbox, rE };
}
function edgePath(a, b, R) {
  if (!R) return `M${a.x},${a.y} C${(a.x + b.x) / 2},${a.y} ${(a.x + b.x) / 2},${b.y} ${b.x},${b.y}`;
  const m = (a.r + b.r) / 2;
  return `M${a.x},${a.y} C${m * Math.cos(a.a)},${m * Math.sin(a.a)} ${m * Math.cos(b.a)},${m * Math.sin(b.a)} ${b.x},${b.y}`;
}
function labelAt(p, R, text, cls, style, gap) {
  gap = gap || 14;
  if (!R) return `<text x="${p.x + gap}" y="${p.y + 4}" class="${cls}" style="${style || ''}">${text}</text>`;
  let deg = (p.a * 180) / Math.PI;
  const left = Math.cos(p.a) < 0;
  if (left) deg += 180;
  return `<text transform="translate(${p.x},${p.y}) rotate(${deg})" x="${left ? -gap : gap}" y="4" text-anchor="${left ? 'end' : 'start'}" class="${cls}" style="${style || ''}">${text}</text>`;
}
function drawMap() {
  const svg = $('msvg');
  if (!svg) return;
  const L = layoutMap(), { P, R } = L, hi = mapHi();
  MAP = L;
  const on = (n) => !hi || hi.all.has(n);
  const dim = (n) => (on(n) ? '' : 'dimmed');
  let g = '';
  L.groups.forEach((gr) => { g += `<path data-k="g:${esc(gr.key)}" class="e" d="${edgePath(P.root, P['g:' + gr.key], R)}" fill="none" stroke="var(--ln)" stroke-width="1.6"/>`; });
  L.groups.forEach((gr) => {
    if (S.collapsed.has(gr.key)) return;
    gr.items.forEach((s) => { const lit = hi && hi.path.has(s.name); g += `<path data-k="g:${esc(gr.key)} e:${esc(s.name)}" class="e ${dim(s.name)}" d="${edgePath(P['g:' + gr.key], P['e:' + s.name], R)}" fill="none" stroke="${lit ? 'var(--acc2)' : 'var(--ln)'}" stroke-width="${lit ? 2 : 1.3}"/>`; });
  });
  L.leaves.filter((l) => l.f && P['f:' + l.s.name + '/' + l.f]).forEach((l) => {
    const id = l.s.name + '/' + l.f, e = P['e:' + l.s.name], f = P['f:' + id], lit = hi && hi.files && hi.files.has(id);
    const off = lblW(l.s.name) + 90;
    const st = R ? { x: (e.r + off) * Math.cos(e.a), y: (e.r + off) * Math.sin(e.a), a: e.a, r: e.r + off } : { x: e.x + off, y: e.y };
    const fe = R ? { ...f, x: (f.r - 8) * Math.cos(f.a), y: (f.r - 8) * Math.sin(f.a), r: f.r - 8 } : { x: f.x - 8, y: f.y };
    g += `<path data-k="e:${esc(l.s.name)} f:${esc(id)}" class="e ${dim(l.s.name)}" d="${edgePath(st, fe, R)}" fill="none" stroke="${lit ? 'var(--acc2)' : 'var(--ln)'}" stroke-width="${lit ? 2 : 1.1}"/>`;
    g += `<g data-k="f:${esc(id)}" class="fl ${dim(l.s.name)}"><circle cx="${f.x}" cy="${f.y}" r="3.2" fill="${lit ? 'var(--acc2)' : 'var(--ink3)'}"/>${labelAt(f, R, 'references/' + esc(l.f), 'sm', lit ? 'fill:var(--acc2)' : '', 8)}</g>`;
  });
  if (S.links) L.list.forEach((s) => s.out.forEach((o) => {
    const a = P['e:' + s.name], b = P['e:' + o];
    if (!a || !b) return;
    const lit = hi && hi.linkEdges && hi.linkEdges.has(s.name + '>' + o);
    let d;
    if (!R) { const bend = Math.min(120, 20 + Math.abs(b.y - a.y) * 0.35); d = `M${a.x - 8},${a.y} C${a.x - bend},${a.y} ${b.x - bend},${b.y} ${b.x - 9},${b.y}`; }
    else { const cx = ((a.x + b.x) / 2) * 0.35, cy = ((a.y + b.y) / 2) * 0.35; const k = (a.r - 9) / a.r; d = `M${a.x * k},${a.y * k} Q${cx},${cy} ${b.x * k},${b.y * k}`; }
    g += `<path data-k="e:${esc(s.name)} e:${esc(o)}" class="e lk" d="${d}" fill="none" stroke="var(--acc2)" stroke-width="${lit ? 2.2 : 1.3}" stroke-dasharray="${lit ? '' : '5 4'}" opacity="${hi && !lit ? 0.1 : lit ? 1 : 0.6}" marker-end="url(#ah2)"/>`;
  }));
  g += `<g data-k="root"><circle cx="${P.root.x}" cy="${P.root.y}" r="9" fill="var(--ink2)"/><text x="${P.root.x}" y="${P.root.y - 18}" text-anchor="middle" class="ar">${ROOT}</text></g>`;
  L.groups.forEach((gr) => {
    const p = P['g:' + gr.key], col = S.collapsed.has(gr.key), lab = `${esc(gr.label)} ${gr.items.length}`;
    g += `<g class="gn" data-g="${esc(gr.key)}" data-k="g:${esc(gr.key)}" tabindex="0" role="button" aria-label="${col ? 'Expand' : 'Collapse'} ${esc(gr.label)}">
      <rect x="${p.x - lblW(lab) / 2 - 8}" y="${p.y - 32}" width="${lblW(lab) + 16}" height="46" fill="transparent"/>
      <circle cx="${p.x}" cy="${p.y}" r="${col ? 11 : 8}" fill="${gr.color}" stroke="var(--bg)" stroke-width="2"/>${col ? `<text x="${p.x}" y="${p.y + 4.5}" text-anchor="middle" style="fill:var(--bg);font:700 13px var(--ui)">+</text>` : ''}
      <text x="${p.x}" y="${p.y - 16}" text-anchor="middle" class="ar">${lab}</text></g>`;
  });
  L.list.forEach((s) => {
    const p = P['e:' + s.name];
    if (!p) return;
    const r = 5 + Math.sqrt(s.lines) / 9, sel = S.sel === s.name, lit = hi && hi.path.has(s.name), hv = S.heat ? heat[s.name] || 0 : 0;
    const shape = s.type === 'skill' ? `<rect x="${p.x - r}" y="${p.y - r}" width="${2 * r}" height="${2 * r}" rx="2.5"` : `<circle cx="${p.x}" cy="${p.y}" r="${r}"`;
    const meta = `${s.mines.length ? `<tspan style="fill:var(--t-got)">▲${s.mines.length}</tspan> ` : ''}<tspan style="${s.lines > RULE ? 'fill:var(--warn)' : ''}">${k1(s.lines)} ln</tspan>${hv ? ` <tspan style="fill:var(--acc2)">×${hv}</tspan>` : ''}`;
    g += `<g class="nd ${dim(s.name)} ${sel ? 'sel' : ''}" data-n="${esc(s.name)}" data-k="e:${esc(s.name)}" tabindex="0" role="button" aria-label="${esc(s.name)}">
      ${sel ? `<circle cx="${p.x}" cy="${p.y}" r="${r + 7}" fill="none" stroke="var(--acc)" stroke-width="2"/>` : ''}
      ${hv ? `<circle cx="${p.x}" cy="${p.y}" r="${r + 5 + hv * 3}" fill="var(--acc2)" opacity=".18"/>` : ''}
      ${shape} fill="${tcol(s.type)}" stroke="${s.lines > RULE ? 'var(--warn)' : lit ? 'var(--acc2)' : 'var(--bg)'}" stroke-width="${s.lines > RULE || lit ? 2.2 : 1.6}"/>
      ${labelAt(p, R, `${esc(s.name)} <tspan class="sm">${meta}</tspan>`, '', lit || sel ? 'fill:#fff' : '', r + 7)}</g>`;
  });
  $('mcontent').innerHTML = g;
  let mg = '';
  L.groups.forEach((gr) => { const p = P['g:' + gr.key]; mg += `<path d="${edgePath(P.root, p, R)}" stroke="#555" stroke-width="3" fill="none"/>`; if (!S.collapsed.has(gr.key)) gr.items.forEach((s) => { const q = P['e:' + s.name]; if (q) mg += `<path d="${edgePath(p, q, R)}" stroke="#444" stroke-width="2" fill="none"/>`; }); mg += `<circle cx="${p.x}" cy="${p.y}" r="14" fill="${gr.color}"/>`; });
  L.list.forEach((s) => { const q = P['e:' + s.name]; if (q) mg += `<circle cx="${q.x}" cy="${q.y}" r="${S.sel === s.name ? 22 : 11}" fill="${S.sel === s.name ? '#fff' : tcol(s.type)}" opacity="${hi && !hi.all.has(s.name) ? 0.25 : 1}"/>`; });
  $('minic').innerHTML = mg;
  const b = L.bbox;
  $('mini').setAttribute('viewBox', `${b.x} ${b.y} ${b.w} ${b.h}`);
  if (!CAM.fitted) { startCam(b); CAM.fitted = true; } else applyCam();
  $('mcount').textContent = hi && S.mapq ? `${hi.all.size} match${hi.all.size === 1 ? '' : 'es'}` : '';
}
function applyCam() {
  const vp = $('vp');
  if (!vp) return;
  vp.setAttribute('transform', `translate(${CAM.x},${CAM.y}) scale(${CAM.k})`);
  $('zpct').textContent = Math.round(CAM.k * 100) + '%';
  const c = $('mapc'), r = $('minirect');
  if (c && r) { r.setAttribute('x', -CAM.x / CAM.k); r.setAttribute('y', -CAM.y / CAM.k); r.setAttribute('width', c.clientWidth / CAM.k); r.setAttribute('height', c.clientHeight / CAM.k); }
  $('msvg').classList.toggle('far', CAM.k < 0.55);
}
let anim = null;
function camTo(x, y, k, animate) {
  if (anim) cancelAnimationFrame(anim);
  if (!animate || matchMedia('(prefers-reduced-motion: reduce)').matches) { Object.assign(CAM, { x, y, k }); applyCam(); return; }
  const s = { ...CAM }, t0 = performance.now();
  const stepA = (t) => { const u = Math.min(1, (t - t0) / 320), e = 1 - (1 - u) ** 3; CAM.x = s.x + (x - s.x) * e; CAM.y = s.y + (y - s.y) * e; CAM.k = s.k + (k - s.k) * e; applyCam(); if (u < 1) anim = requestAnimationFrame(stepA); };
  anim = requestAnimationFrame(stepA);
}
function fitTo(b, animate) {
  const c = $('mapc'), W = c.clientWidth, H = c.clientHeight;
  const k = Math.max(0.12, Math.min(2.2, Math.min(W / b.w, H / b.h) * 0.94));
  camTo(W / 2 - (b.x + b.w / 2) * k, H / 2 - (b.y + b.h / 2) * k + 20, k, animate);
}
function startCam(b) {
  const c = $('mapc'), W = c.clientWidth, H = c.clientHeight;
  const kf = Math.min(W / b.w, H / b.h) * 0.94;
  if (MAP.R || kf >= 0.85 || W < 700) { fitTo(b, false); return; }
  const k = Math.min(1, Math.max(kf, 0.85, (W - 60) / b.w));
  camTo(30 - b.x * k, 110 - (b.y + 50) * k, k, false);
}
function ensureVisible(n) {
  const p = MAP && MAP.P['e:' + n];
  if (!p) return;
  const c = $('mapc'), right = c.clientWidth - ($('ins').classList.contains('open') && innerWidth > 820 ? 440 : 40);
  const sx = CAM.x + p.x * CAM.k, sy = CAM.y + p.y * CAM.k;
  const lab = (n.length * 7.6 + 120) * CAM.k;
  let dx = 0, dy = 0;
  if (sx + lab > right) dx = right - (sx + lab);
  if (sx + dx < 40) dx = 40 - sx;
  if (sy < 120) dy = 120 - sy; else if (sy > c.clientHeight - 120) dy = c.clientHeight - 120 - sy;
  if (dx || dy) camTo(CAM.x + dx, CAM.y + dy, CAM.k, true);
}
function zoomAt(px, py, f) {
  const k = Math.max(0.12, Math.min(4, CAM.k * f));
  CAM.x = px - ((px - CAM.x) * k) / CAM.k; CAM.y = py - ((py - CAM.y) * k) / CAM.k; CAM.k = k; applyCam();
}
function focusNode(n) {
  const p = MAP && MAP.P['e:' + n];
  if (!p) return;
  const c = $('mapc'), k = Math.max(CAM.k, 1.3);
  camTo(c.clientWidth / 2 - p.x * k - 80, c.clientHeight / 2 - p.y * k, k, true);
}
function fitMatches() {
  if (!MAP || !S.mapq) return;
  const hi = hiSearch(S.mapq);
  if (!hi || !hi.all.size) return;
  const ps = [...hi.all].map((n) => MAP.P['e:' + n]).filter(Boolean);
  if (!ps.length) return;
  const xs = ps.map((p) => p.x), ys = ps.map((p) => p.y);
  fitTo({ x: Math.min(...xs) - 60, y: Math.min(...ys) - 60, w: Math.max(...xs) - Math.min(...xs) + 420, h: Math.max(...ys) - Math.min(...ys) + 120 }, true);
}
function hoverOn(n) {
  const svg = $('msvg');
  if (!n) { svg.classList.remove('hovering'); svg.querySelectorAll('.nb').forEach((e) => e.classList.remove('nb')); mapHover = null; return; }
  if (mapHover === n) return;
  mapHover = n;
  const s = byName[n], keys = new Set(['e:' + n, 'g:' + (S.group === 'type' ? s.type : s.domain)]);
  [...s.out, ...s.in].forEach((o) => keys.add('e:' + o));
  s.references.forEach((f) => keys.add('f:' + n + '/' + f));
  svg.querySelectorAll('.nb').forEach((e) => e.classList.remove('nb'));
  svg.querySelectorAll('[data-k]').forEach((el) => { if (el.dataset.k.split(' ').every((k) => keys.has(k))) el.classList.add('nb'); });
  svg.classList.add('hovering');
}
function vMap() {
  return `<div class="mapwrap">
    <div class="mapc" id="mapc"><svg id="msvg" role="img" aria-label="Knowledge map. Drag to pan, scroll to zoom."><defs><marker id="ah2" viewBox="0 0 8 8" refX="6" refY="4" markerWidth="6" markerHeight="6" orient="auto"><path d="M0,0 L8,4 L0,8 z" fill="var(--acc2)"/></marker></defs><g id="vp"><g id="mcontent"></g></g></svg></div>
    <div class="hudbar">
      <div class="hud">
        <button type="button" class="hb" id="h-files" title="Explorer">${ICON.files}<span>Files</span></button>
        <div class="seg2" role="group" aria-label="Layout"><button type="button" data-lay="tree" class="${S.layout === 'tree' ? 'on' : ''}">Tree</button><button type="button" data-lay="radial" class="${S.layout === 'radial' ? 'on' : ''}">Radial</button></div>
        <div class="seg2" role="group" aria-label="Group by"><button type="button" data-grp="type" class="${S.group === 'type' ? 'on' : ''}">By type</button><button type="button" data-grp="area" class="${S.group === 'area' ? 'on' : ''}">By area</button></div>
      </div>
      <div class="hud">${TORDER.map((t) => `<button type="button" class="tchip ${S.show.has(t) ? 'on' : ''}" data-show="${t}" title="${esc(TYPES[t].blurb)}">${glyph(t)}${{ skill: 'Skills', runbook: 'Runbooks', gotcha: 'Gotchas', guide: 'Guides', map: 'Maps', reference: 'Refs', unset: 'Unclassified' }[t]}<b>${typeN[t]}</b></button>`).join('')}</div>
      <div class="hud grow">
        <div class="msearch"><input id="mapq" class="inp" type="search" placeholder="Find… (Enter zooms)" value="${esc(S.mapq)}" aria-label="Find in map"><span id="mcount" class="mn"></span></div>
        <label class="ck"><input type="checkbox" id="t-links" ${S.links ? 'checked' : ''}>links</label>
        <label class="ck"><input type="checkbox" id="t-refs" ${S.refs ? 'checked' : ''}>references</label>
        <label class="ck" title="Visit counts from ${SAMPLE ? 'example' : 'logged'} traces"><input type="checkbox" id="t-heat" ${S.heat ? 'checked' : ''}>heat</label>
        <button type="button" class="hb" id="h-ins" title="Details">${ICON.panel}<span>Details</span></button>
      </div>
    </div>
    <div class="hud hudbl"><span class="tg">${glyph('skill', 10)}skill: run it</span><span class="tg">${glyph('map', 10)}knowledge: read it</span><span class="tg"><i class="ring"></i>&gt;${RULE} lines</span><span class="tg"><i class="dash"></i>links to</span><span class="hint">drag to pan · scroll or pinch to zoom · double-click to focus · click a group to fold</span></div>
    <div class="hudbr">
      <div class="hud mini"><svg id="mini" aria-hidden="true"><g id="minic"></g><rect id="minirect" fill="rgba(0,120,212,.12)" stroke="var(--acc)" vector-effect="non-scaling-stroke" stroke-width="1.5"/></svg></div>
      <div class="hud zoom"><button type="button" class="hb" id="z-out" aria-label="Zoom out">−</button><span id="zpct" class="mn">100%</span><button type="button" class="hb" id="z-in" aria-label="Zoom in">+</button><button type="button" class="hb" id="z-fit">Fit</button></div>
    </div>
  </div>`;
}
function bindMap() {
  const c = $('mapc'), svg = $('msvg');
  CAM.fitted = false;
  drawMap();
  if (ro) ro.disconnect();
  let lw = c.clientWidth, lh = c.clientHeight;
  ro = new ResizeObserver(() => { if (Math.abs(c.clientWidth - lw) > 2 || Math.abs(c.clientHeight - lh) > 2) { CAM.x += (c.clientWidth - lw) / 2; CAM.y += (c.clientHeight - lh) / 2; lw = c.clientWidth; lh = c.clientHeight; applyCam(); } });
  ro.observe(c);
  const pts = new Map();
  let drag = null, moved = 0, pinch = null;
  svg.addEventListener('pointerdown', (e) => {
    svg.setPointerCapture(e.pointerId);
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pts.size === 1) { drag = { x: e.clientX, y: e.clientY, cx: CAM.x, cy: CAM.y, t: e.target }; moved = 0; }
    if (pts.size === 2) { const [a, b] = [...pts.values()]; pinch = { d: Math.hypot(a.x - b.x, a.y - b.y), k: CAM.k }; drag = null; }
  });
  svg.addEventListener('pointermove', (e) => {
    if (pts.has(e.pointerId)) pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pinch && pts.size === 2) { const [a, b] = [...pts.values()], r = c.getBoundingClientRect(); const d = Math.hypot(a.x - b.x, a.y - b.y); zoomAt((a.x + b.x) / 2 - r.left, (a.y + b.y) / 2 - r.top, (pinch.k * d) / pinch.d / CAM.k); return; }
    if (drag) { moved = Math.max(moved, Math.hypot(e.clientX - drag.x, e.clientY - drag.y)); if (moved > 3) { svg.classList.add('grabbing'); CAM.x = drag.cx + e.clientX - drag.x; CAM.y = drag.cy + e.clientY - drag.y; applyCam(); tip(''); } return; }
    const nd = e.target.closest && e.target.closest('.nd');
    if (nd) { const s = byName[nd.dataset.n]; hoverOn(s.name); tip(`<b>${esc(s.name)}</b> · ${TYPES[s.type].label}<br>${fmt(s.lines)} lines · ~${s.tok} tok · ${s.references.length} refs${heat[s.name] ? ` · ${heat[s.name]} trace${heat[s.name] > 1 ? 's' : ''}` : ''}`, e.clientX, e.clientY); }
    else { hoverOn(null); tip(''); }
  });
  const up = (e) => {
    pts.delete(e.pointerId);
    if (pts.size < 2) pinch = null;
    svg.classList.remove('grabbing');
    if (drag && moved <= 3) {
      const nd = drag.t.closest && drag.t.closest('.nd'), gn = drag.t.closest && drag.t.closest('.gn');
      if (nd) select(nd.dataset.n, true);
      else if (gn) toggleGroup(gn.dataset.g);
      else if (S.sel) select(null);
    }
    drag = null;
  };
  svg.addEventListener('pointerup', up);
  svg.addEventListener('pointercancel', up);
  svg.addEventListener('pointerleave', () => { hoverOn(null); tip(''); });
  svg.addEventListener('dblclick', (e) => { const nd = e.target.closest('.nd'); const r = c.getBoundingClientRect(); if (nd) focusNode(nd.dataset.n); else zoomAt(e.clientX - r.left, e.clientY - r.top, 1.6); });
  svg.addEventListener('wheel', (e) => { e.preventDefault(); const r = c.getBoundingClientRect(); zoomAt(e.clientX - r.left, e.clientY - r.top, Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0018))); }, { passive: false });
  svg.addEventListener('keydown', (e) => {
    const nd = e.target.closest && e.target.closest('.nd'), gn = e.target.closest && e.target.closest('.gn');
    if (e.key === 'Enter' || e.key === ' ') { if (nd) { e.preventDefault(); select(nd.dataset.n, true); focusNode(nd.dataset.n); } else if (gn) { e.preventDefault(); toggleGroup(gn.dataset.g); } }
  });
  svg.addEventListener('focusin', (e) => { const nd = e.target.closest && e.target.closest('.nd'); if (nd) { const p = MAP.P['e:' + nd.dataset.n]; const sx = CAM.x + p.x * CAM.k, sy = CAM.y + p.y * CAM.k; if (sx < 40 || sy < 90 || sx > c.clientWidth - 200 || sy > c.clientHeight - 90) focusNode(nd.dataset.n); } });
  const mini = $('mini');
  const miniGo = (e) => { const r = mini.getBoundingClientRect(), b = MAP.bbox, s = Math.max(b.w / r.width, b.h / r.height); const ox = (r.width - b.w / s) / 2, oy = (r.height - b.h / s) / 2; const x = b.x + (e.clientX - r.left - ox) * s, y = b.y + (e.clientY - r.top - oy) * s; CAM.x = c.clientWidth / 2 - x * CAM.k; CAM.y = c.clientHeight / 2 - y * CAM.k; applyCam(); };
  let md = false;
  mini.addEventListener('pointerdown', (e) => { md = true; mini.setPointerCapture(e.pointerId); miniGo(e); });
  mini.addEventListener('pointermove', (e) => { if (md) miniGo(e); });
  mini.addEventListener('pointerup', () => { md = false; });
  $('z-in').onclick = () => zoomAt(c.clientWidth / 2, c.clientHeight / 2, 1.3);
  $('z-out').onclick = () => zoomAt(c.clientWidth / 2, c.clientHeight / 2, 1 / 1.3);
  $('z-fit').onclick = () => fitTo(MAP.bbox, true);
  $('h-files').onclick = () => togglePanel('ex');
  $('h-ins').onclick = () => togglePanel('ins');
  document.querySelectorAll('[data-lay]').forEach((b) => { b.onclick = () => { S.layout = b.dataset.lay; save(); document.querySelectorAll('[data-lay]').forEach((x) => x.classList.toggle('on', x === b)); CAM.fitted = false; drawMap(); }; });
  document.querySelectorAll('[data-grp]').forEach((b) => { b.onclick = () => { S.group = b.dataset.grp; S.collapsed.clear(); save(); document.querySelectorAll('[data-grp]').forEach((x) => x.classList.toggle('on', x === b)); CAM.fitted = false; drawMap(); }; });
  document.querySelectorAll('[data-show]').forEach((b) => { b.onclick = () => { const t = b.dataset.show; if (S.show.has(t) && S.show.size > 1) S.show.delete(t); else S.show.add(t); b.classList.toggle('on', S.show.has(t)); drawMap(); }; });
  $('mapq').oninput = (e) => { S.mapq = e.target.value; drawMap(); };
  $('mapq').onkeydown = (e) => { if (e.key === 'Enter') { e.preventDefault(); fitMatches(); } };
  $('t-links').onchange = (e) => { S.links = e.target.checked; drawMap(); };
  $('t-refs').onchange = (e) => { S.refs = e.target.checked; CAM.fitted = false; drawMap(); };
  $('t-heat').onchange = (e) => { S.heat = e.target.checked; drawMap(); };
}
function toggleGroup(k) { if (S.collapsed.has(k)) S.collapsed.delete(k); else S.collapsed.add(k); drawMap(); const nx = document.querySelector(`.gn[data-g="${CSS.escape(k)}"]`); if (nx) nx.focus({ preventScroll: true }); }
function togglePanel(id) {
  const el = $(id), open = !el.classList.contains('open');
  el.classList.toggle('open', open);
  if (open && id === 'ex' && innerWidth <= 820) $('ins').classList.remove('open');
  $('scrimx').classList.toggle('open', innerWidth <= 820 && ($('ins').classList.contains('open') || $('ex').classList.contains('open')));
  syncPanelBtns();
}
function syncPanelBtns() {
  document.body.classList.toggle('exopen', $('ex').classList.contains('open'));
  document.body.classList.toggle('insopen', $('ins').classList.contains('open'));
  ['ex', 'ins'].forEach((id) => { const b = $(id === 'ex' ? 'h-files' : 'h-ins'); if (b) b.classList.toggle('on', $(id).classList.contains('open')); });
}

/* ---------- view: traces ---------- */
const SCHEMA = `{
  "id": "sess_8f2c…",                  // CCR x-claude-code-session-id
  "task": "first user message",
  "host": "workstation", "model": "claude-opus-5-5",
  "started": "2026-12-01T14:02:00Z",
  "outcome": "resolved | abandoned | unknown",
  "events": [                            // in order, dt = seconds since start
    { "dt": 0,  "type": "listing",  "tokens": 13179 },
    { "dt": 2,  "type": "match",    "node": "deploy-runbook", "text": "why it was picked" },
    { "dt": 3,  "type": "read",     "node": "deploy-runbook", "file": "SKILL.md" },
    { "dt": 6,  "type": "ref",      "node": "style-guide", "file": "references/patterns.md" },
    { "dt": 9,  "type": "follow",   "from": "a-skill", "node": "b-skill", "text": "why" },
    { "dt": 12, "type": "miss",     "node": "a-skill", "text": "why it was the wrong file" },
    { "dt": 80, "type": "done",     "text": "what came out" }
  ]
}`;
function vTraces() {
  const n = TRACES.length;
  const avgNodes = n ? (TSTATS.reduce((a, st) => a + st.nodes.size, 0) / n).toFixed(1) : '0';
  const inv = TSTATS.reduce((a, st) => a + st.inv, 0), refsN = TSTATS.reduce((a, st) => a + st.refs.length, 0);
  return head(`${ROOT} › traces`, 'How agents walk the tree in real sessions',
    `Each trace is one Claude Code session, rebuilt from its transcript: every Skill tool call and every Read of a file in the skills repo, in order, subagents included. Only what the transcript proves; no guessed reasons or outcomes. Sessions on other machines are not here.${BABY ? ' Baby mode shows only sessions that touched showcase skills alone, with prompts hidden.' : ''}`,
    [[n, 'sessions'], [avgNodes, 'skills per session'], [inv, 'Skill calls'], [refsN, 'reference reads']])
    + `<div class="bodyp">
    ${n ? '' : `<div class="banner"><b>No sessions to show.</b> ${REAL.length ? 'All recent sessions touched skills hidden by baby mode (press B).' : 'No transcript in the last 600 sessions read or invoked a skill.'}</div>`}
    <div class="trwrap"><div class="trlist">${TRACES.map((t, i) => { const st = TSTATS[i]; return `<button type="button" class="sc ${S.trace === i ? 'on' : ''}" data-tr="${i}">
      <span class="sct">${esc(t.task)}</span><span class="scm">${esc((t.started || '').slice(0, 16).replace('T', ' '))} · ${esc(t.host || '')} · ${esc(t.id || '')} · ${esc(t.model || '')}</span>
      <span class="scs"><span>${st.nodes.size} skills</span><span>${st.inv} calls</span><span>${st.refs.length} refs</span></span></button>`; }).join('')}</div>
    <div class="trdetail" id="trdetail">
      <div id="tinfo" class="card"></div>
      <div id="replay"></div>
      <div id="tctx"></div>
    </div></div>
    <h2 class="h2">Patterns across ${n} session${n === 1 ? '' : 's'}</h2>
    <div class="grid3" id="patterns"></div></div>`;
}
function drawReplay() {
  const t = TRACES[S.trace];
  if (!t) { $('replay').innerHTML = ''; return; }
  const last = t.events.length - 1;
  S.step = Math.min(S.step, last);
  const e = t.events[S.step];
  $('replay').innerHTML = `<div class="rp card">
    <div class="rph"><div class="ctl">
      <button type="button" class="ib" data-st="first" aria-label="First step">⏮</button><button type="button" class="ib" data-st="prev" aria-label="Previous step">◀</button>
      <button type="button" class="ib play" data-st="play">${timer ? 'Pause' : 'Play'}</button>
      <button type="button" class="ib" data-st="next" aria-label="Next step">▶</button><button type="button" class="ib" data-st="last" aria-label="Last step">⏭</button></div>
      <input type="range" id="scrub" min="0" max="${last}" value="${S.step}" aria-label="Step">
      <span class="stepn mn">step ${S.step + 1}/${last + 1} · ${dtf(e.dt)}</span></div>
    <div class="lgd"><span><i class="gl ci" style="background:var(--t-run)"></i>read or invoked</span><span><i class="bdg">1</i>order entered</span></div>
    <div class="rpb"><div class="scroll"><div class="svgbox" id="ptree"></div></div><ol class="tl">${t.events.map((ev, i) => `<li class="ev ${ev.type} ${i === S.step ? 'cur' : ''} ${i > S.step ? 'fut' : ''}" data-i="${i}"><span class="et mn">${dtf(ev.dt)}</span><span class="ek">${EVT[ev.type] || ev.type}</span>
        <span class="ed2">${ev.type === 'listing' ? `${fmt(ev.tokens)} tok of descriptions loaded` : ''}${ev.node ? `<button type="button" class="lnk" data-sel="${esc(ev.node)}">${esc(ev.node)}</button>` : ''}${ev.file ? `<span class="mn dimf"> / ${ev.type === 'ref' ? 'references/' : ''}${esc(ev.file)}</span>` : ''}${ev.text ? `<span class="why">${esc(ev.text)}</span>` : ''}</span></li>`).join('')}</ol></div></div>`;
  const cur = $('replay').querySelector('.ev.cur'), tl = $('replay').querySelector('.tl');
  if (cur && tl) tl.scrollTop = Math.max(0, cur.offsetTop - tl.clientHeight / 2);
  const box = $('ptree'), draw = () => treeSvg(box, hiTrace(t, S.step), { only: true });
  mount(box, draw);
  $('scrub').oninput = (ev) => { S.step = +ev.target.value; stop(); drawReplay(); };
  $('replay').querySelectorAll('[data-st]').forEach((b) => { b.onclick = () => stepCtl(b.dataset.st); });
  $('replay').querySelectorAll('.ev').forEach((li) => { li.onclick = (ev) => { if (ev.target.closest('[data-sel]')) return; S.step = +li.dataset.i; stop(); drawReplay(); }; });
  $('replay').querySelectorAll('[data-sel]').forEach((b) => { b.onclick = () => select(b.dataset.sel, true); });
  try { drawCtx(); } catch (e) { /* trace detail is optional */ }
}

/* ---------- trace detail: real context growth + composition ---------- */
const TDC = {};
async function loadTraceDetail() {
  const t = TRACES[S.trace], info = $('tinfo'), box = $('tctx');
  if (!info || !box || !t) return;
  if (TDC[t.id]) { S.td = TDC[t.id]; drawTInfo(); drawCtx(); return; }
  const myId = t.id;
  info.innerHTML = '<p class="dimf sm2">loading gateway context…</p>';
  box.innerHTML = '';
  try {
    const r = await fetch('/api/trace-detail?id=' + encodeURIComponent(t.id));
    const d = await r.json();
    if (TRACES[S.trace].id !== myId) return;
    if (d.error) { info.innerHTML = `<p class="dimf sm2">${esc(d.error)}</p>`; return; }
    TDC[t.id] = d; S.td = d; drawTInfo(); drawCtx();
  } catch (e) { info.innerHTML = `<p class="dimf sm2">trace detail unavailable: ${esc(String(e))}</p>`; }
}
function drawTInfo() {
  const d = S.td, info = $('tinfo');
  if (!info || !d) return;
  info.innerHTML = `<div class="card"><h3 class="sh">${esc(d.task)}</h3>
    <dl class="kvs"><dt>session</dt><dd class="mono">${esc(d.id)}</dd><dt>host</dt><dd>${esc(d.host)}</dd><dt>started</dt><dd class="mono">${esc((d.started || '').slice(0, 19).replace('T', ' '))}Z</dd><dt>model</dt><dd>${esc(d.model || '')}</dd><dt>base listing</dt><dd>~${fmt(d.base_tokens)} tok</dd><dt>gateway calls</dt><dd>${d.growth.length}</dd></dl>
    <p class="sm2 dimf">Growth is the real input-token size of each gateway call, i.e. the context the model actually saw. The treemap shows where that context comes from: the always-on base plus every skill read so far (estimated from file sizes). Scrub steps to watch it build.</p></div>`;
}
function drawCtx() {
  const d = S.td, box = $('tctx');
  if (!box) return;
  if (!d) { box.innerHTML = ''; return; }
  const t = TRACES[S.trace];
  const evs = t.events || [];
  const e = evs[Math.min(S.step, evs.length - 1)] || { dt: 0 };
  const touched = {}, added = [];
  evs.slice(0, S.step + 1).forEach((ev) => { if (ev.node && d.skills[ev.node] && !touched[ev.node]) { touched[ev.node] = true; added.push(ev); } });
  const curNode = (evs[S.step] || {}).node || null;
  const kids = [{ name: 'always-on base', v: d.base_tokens, base: true }]
    .concat(Object.keys(touched).map((n) => ({ name: n, v: (d.skills[n] || {}).est || 1 })));
  const W = Math.max(420, box.clientWidth || 900), GH = 150, TMH = 200;
  const gm = { t: 12, r: 16, b: 24, l: 52 };
  const maxdt = Math.max(evs.length ? evs[evs.length - 1].dt : 0, ...d.growth.map((p) => p.dt), 30);
  const maxIn = Math.max(1, ...d.growth.map((p) => p.input));
  const xs = (v) => gm.l + (v / maxdt) * (W - gm.l - gm.r);
  const ys = (v) => GH - gm.b - (v / maxIn) * (GH - gm.t - gm.b);
  const ctxAt = (dt) => peakAt(dt);
  let peak = 0;
  const peakAt = (dt) => { let p = 0; d.growth.forEach((g) => { if (g.dt <= dt && g.input > p) p = g.input; }); return p; };
  let area = '', line = '';
  d.growth.forEach((p, i) => {
    if (p.input > peak) peak = p.input;
    const x = xs(p.dt), y = ys(peak);
    line += (i ? 'L' : 'M') + x + ',' + y;
    if (i === 0) area = 'M' + x + ',' + (GH - gm.b);
    area += ' L' + x + ',' + y;
  });
  if (d.growth.length) area += ' L' + xs(d.growth[d.growth.length - 1].dt) + ',' + (GH - gm.b) + ' Z';
  const marks = evs.filter((ev) => ev.node && ev.type !== 'listing').map((ev) => {
    const x = xs(Math.min(ev.dt, maxdt));
    let inp = 0; d.growth.forEach((p) => { if (p.dt <= ev.dt && p.input > inp) inp = p.input; });
    return { x, y: ys(inp || maxIn * 0.06), ev };
  });
  const cx = xs(Math.min(e.dt, maxdt)), curInp = ctxAt(Math.min(e.dt, maxdt));
  box.innerHTML = `
    <div class="tctxblock">
      <div class="sec2">Context growth — input tokens per gateway call (real)</div>
      <svg id="gsvg" width="${W}" height="${GH}"></svg>
      <div class="sec2" style="margin-top:14px">Context composition at step ${S.step + 1}/${evs.length} — ~${fmt(ctxAt(Math.min(e.dt, maxdt)))} tok total${curNode && d.skills[curNode] ? `, <b style="color:var(--acc2)">${esc(curNode)}</b> just added` : ''}</div>
      <div id="tmap"></div>
      <p class="sm2 dimf">Block area ≈ that skill's SKILL.md + references size (est. tokens). The outlined block is what this step appended; hover for detail.</p>
    </div>`;
  const svg = document.getElementById('gsvg');
  let s = '';
  s += `<line x1="${gm.l}" y1="${GH - gm.b}" x2="${W - gm.r}" y2="${GH - gm.b}" stroke="var(--ln)"/>`;
  s += `<line x1="${gm.l}" y1="${gm.t}" x2="${gm.l}" y2="${GH - gm.b}" stroke="var(--ln)"/>`;
  [0.25, 0.5, 0.75, 1].forEach((tv) => { const y = ys(maxIn * tv); s += `<line x1="${gm.l}" y1="${y}" x2="${W - gm.r}" y2="${y}" stroke="var(--ln)" stroke-dasharray="2 4" opacity="0.5"/><text x="${gm.l - 6}" y="${y + 3}" text-anchor="end" class="sm" style="fill:var(--ink3)">${k1(maxIn * tv)}</text>`; });
  if (area) {
    s += `<defs><clipPath id="gclip"><rect x="${gm.l}" y="0" width="${Math.max(0, cx - gm.l)}" height="${GH}"/></clipPath></defs>`;
    s += `<path d="${area}" fill="var(--accs)" opacity="0.14"/><path d="${line}" fill="none" stroke="var(--acc)" opacity="0.25" stroke-width="1.6"/>`;
    s += `<g clip-path="url(#gclip)"><path d="${area}" fill="var(--accs)" opacity="0.55"/><path d="${line}" fill="none" stroke="var(--acc)" stroke-width="1.8"/></g>`;
  }
  marks.forEach((m) => { s += `<circle cx="${m.x}" cy="${m.y}" r="4" opacity="${m.x <= cx ? 1 : 0.3}" fill="var(--t-skill)" stroke="var(--bg)" stroke-width="1.5"><title>${esc(m.ev.node)} (+${dtf(m.ev.dt)})</title></circle>`; });
  s += `<line x1="${cx}" y1="${gm.t}" x2="${cx}" y2="${GH - gm.b}" stroke="var(--acc2)" stroke-width="1.5" stroke-dasharray="3 3"/>`;
  s += `<text x="${cx + 6 > W - gm.r - 130 ? W - gm.r - 4 : cx + 6}" y="${gm.t + 12}" class="sm" text-anchor="${cx + 6 > W - gm.r - 130 ? 'end' : 'start'}" style="fill:var(--acc2)">ctx ≈ ${fmt(curInp)} tok</text>`;
  s += `<text x="${W - gm.r}" y="${GH - gm.b + 16}" text-anchor="end" class="sm" style="fill:var(--ink3)">+${dtf(maxdt)}</text>`;
  s += `<text x="${gm.l}" y="${GH - gm.b + 16}" class="sm" style="fill:var(--ink3)">0s</text>`;
  svg.innerHTML = s;
  if (!window.d3) return;
  const root = { name: 'root', children: kids.map((k) => ({ ...k, value: Math.max(1, k.v) })) };
  const h = d3.hierarchy(root).sum((x) => x.value).sort((a, b) => b.value - a.value);
  d3.treemap().size([W, TMH]).paddingInner(2).round(true)(h);
  let rects = '';
  h.leaves().forEach((leaf) => {
    const isBase = !!leaf.data.base, isNew = !isBase && leaf.data.name === curNode;
    const type = isBase ? null : ((byName[leaf.data.name] || {}).type || 'unset');
    const fill = isBase ? 'var(--p2)' : `var(${TVAR[type] || '--t-un'})`;
    rects += `<g><rect x="${leaf.x0}" y="${leaf.y0}" width="${leaf.x1 - leaf.x0}" height="${leaf.y1 - leaf.y0}" rx="4" fill="${fill}" opacity="${isNew ? 1 : 0.82}" stroke="${isNew ? 'var(--acc2)' : 'var(--bg)'}" stroke-width="${isNew ? 2.5 : 1}"><title>${esc(leaf.data.name)} — ~${fmt(leaf.data.value)} tok${isNew ? ' (added this step)' : ''}</title></rect>`;
    if (leaf.x1 - leaf.x0 > 92 && leaf.y1 - leaf.y0 > 30) {
      rects += `<text x="${leaf.x0 + 8}" y="${leaf.y0 + 16}" class="sm" style="fill:${isBase ? 'var(--ink)' : '#fff'};font-weight:600">${esc(leaf.data.name.length > (leaf.x1 - leaf.x0) / 7.2 ? leaf.data.name.slice(0, Math.floor((leaf.x1 - leaf.x0) / 7.2) - 1) + '…' : leaf.data.name)}${isNew ? ' ●' : ''}</text>`;
      if (leaf.y1 - leaf.y0 > 46) rects += `<text x="${leaf.x0 + 8}" y="${leaf.y0 + 32}" class="sm" style="fill:${isBase ? 'var(--ink3)' : 'rgba(255,255,255,0.8)'}">~${fmt(leaf.data.value)} tok</text>`;
    }
    rects += `</g>`;
  });
  document.getElementById('tmap').innerHTML = `<svg width="${W}" height="${TMH}">${rects}</svg>`;
}
function stop() { if (timer) { clearInterval(timer); timer = null; } }
function stepCtl(k) {
  const last = TRACES[S.trace].events.length - 1;
  if (k === 'play') { if (timer) stop(); else { if (S.step >= last) S.step = 0; timer = setInterval(() => { if (S.step >= last) { stop(); } else S.step++; drawReplay(); }, 900); } drawReplay(); return; }
  stop();
  S.step = { first: 0, prev: Math.max(0, S.step - 1), next: Math.min(last, S.step + 1), last }[k];
  drawReplay();
}
function drawPatterns() {
  const visits = Object.entries(heat).sort((a, b) => b[1] - a[1]);
  const entries = {};
  TSTATS.forEach((st) => { if (st.entry) entries[st.entry] = (entries[st.entry] || 0) + 1; });
  const unused = ALL.filter((s) => !heat[s.name]);
  const max = visits.length ? visits[0][1] : 1;
  const rows = (arr, m) => arr.map(([n, v]) => `<button type="button" class="rw cmp" data-sel="${esc(n)}"><span class="nn">${glyph(byName[n].type)} ${esc(n)}</span><span class="bb"><i style="width:${(100 * v) / m}%;background:var(--acc2)"></i></span><span class="vv">${v}</span></button>`).join('');
  $('patterns').innerHTML = `
    <div class="card"><h3 class="sh">Most visited</h3><p class="shs">Sessions that touched each entry.</p><div class="rows">${rows(visits.slice(0, 10), max) || '<p class="shs">no data</p>'}</div></div>
    <div class="card"><h3 class="sh">Entry points</h3><p class="shs">The first skill each session touched.</p><div class="rows">${rows(Object.entries(entries).sort((a, b) => b[1] - a[1]), Math.max(1, ...Object.values(entries)))}</div>
      ${TRACES.map((t, i) => t.events.filter((e) => e.type === 'miss').map((e) => `<p class="miss"><b>Wrong turn</b> at <button type="button" class="lnk" data-sel="${esc(e.node)}">${esc(e.node)}</button>: ${esc(e.text || '')}</p>`).join('')).join('')}</div>
    <div class="card"><h3 class="sh">Never visited (${unused.length})</h3><p class="shs">Entries no session in this window reached. Candidates for better triggers, links, or pruning.</p><div class="chs pad">${unused.map((s) => `<button type="button" class="chb" data-sel="${esc(s.name)}">${glyph(s.type)} ${esc(s.name)}</button>`).join('')}</div></div>`;
  $('patterns').querySelectorAll('[data-sel]').forEach((b) => { b.onclick = () => select(b.dataset.sel, true); });
}
function bindTraces() {
  document.querySelectorAll('[data-tr]').forEach((b) => { b.onclick = () => { S.trace = +b.dataset.tr; S.step = 999; stop(); document.querySelectorAll('[data-tr]').forEach((x) => x.classList.toggle('on', x === b)); drawReplay(); loadTraceDetail(); }; });
  const c = $('copy-schema');
  if (c) c.onclick = async () => { try { await navigator.clipboard.writeText(SCHEMA); c.textContent = 'Copied'; } catch (e) { c.textContent = 'Copy blocked'; } };
  drawReplay(); loadTraceDetail(); drawPatterns();
}

/* ---------- view: context ---------- */
function vContext() {
  const T = CTX.total_tokens_est, B = CTX.budget_tokens;
  const longest = [...ALL].sort((a, b) => b.lines - a.lines).slice(0, 12);
  const kbTok = ALL.filter((s) => isKb(s.type)).reduce((a, s) => a + s.tok, 0);
  return head(`${ROOT} › context`, `The always-on listing uses ${ratio.toFixed(1)}× its token budget`,
    `Every always-on entry's description sits in every session, skills and knowledge alike, budgeted at 1% of a 200k context (${fmt(B)} tok). On overflow Claude Code silently drops the least-invoked. ${CTX.count} of ${TOTAL} entries are always-on; the rest live in library/ and cost nothing until read.`,
    [[fmt(T), 'tok every session', 'w'], [fmt(B), 'tok budget'], [k1(kbTok), 'tok of it is knowledge', 'a']])
    + `<div class="bodyp"><div class="card bud"><div class="btrack"><div class="b1" style="width:${T ? (100 * pubTok) / T : 0}%">${ALL.filter((x) => x.tok > 0).length} shown · ${k1(pubTok)}</div><div class="b2">${CTX.count - ALL.filter((x) => x.tok > 0).length} hidden by baby mode · ${k1(T - pubTok)}</div><div class="bm" style="left:${(100 * B) / T}%"><span>budget ${k1(B)}</span></div></div><div class="bax"><span>0</span><span>${fmt(T)} tok</span></div></div>
    <div class="grid2">
      <div class="card"><h3 class="sh">Where the ${k1(pubTok)} visible tokens go</h3><p class="shs">One block per description, sized by listing cost, coloured by type. Faded blocks would be dropped if the budget were enforced.</p><div class="tm" id="tm"></div><div class="tools pad">${TORDER.map((t) => `<span class="tg">${glyph(t)}${TYPES[t].plural}</span>`).join('')}</div></div>
      <div class="card"><h3 class="sh">Longest bodies (paid only when read)</h3><p class="shs">${overRule.length} of ${ALL.length} break the ${RULE}-line rule; depth belongs in references/.</p><div class="rows">${longest.map((s) => `<button type="button" class="rw" data-sel="${esc(s.name)}"><span class="nn">${glyph(s.type)} ${esc(s.name)}</span><span class="bb"><i style="width:${(100 * s.lines) / longest[0].lines}%;${s.lines > RULE ? '' : 'background:var(--ink3)'}"></i></span><span class="vv" style="${s.lines > RULE ? 'color:var(--warn)' : ''}">${fmt(s.lines)} ln</span></button>`).join('')}</div></div>
    </div></div>`;
}
function bindContext() {
  const box = $('tm');
  const draw = () => {
    const W = box.clientWidth, H = box.clientHeight, out = [];
    const items = ALL.filter((x) => x.tok > 0).sort((p, q) => q.tok - p.tok), sum = items.reduce((t, x) => t + x.tok, 0);
    let rest = items.map((x) => ({ s: x, a: (x.tok * W * H) / sum })), R = { x: 0, y: 0, w: W, h: H };
    const worst = (row, side) => { const t = row.reduce((u, z) => u + z.a, 0), mx = Math.max(...row.map((z) => z.a)), mn = Math.min(...row.map((z) => z.a)); return Math.max((side * side * mx) / (t * t), (t * t) / (side * side * mn)); };
    while (rest.length) {
      const side = Math.min(R.w, R.h);
      let row = [rest[0]], i = 1;
      while (i < rest.length && worst([...row, rest[i]], side) <= worst(row, side)) row.push(rest[i++]);
      const t = row.reduce((u, z) => u + z.a, 0);
      if (R.w >= R.h) { const cw = t / R.h; let yy = R.y; row.forEach((z) => { const hh = z.a / cw; out.push({ s: z.s, x: R.x, y: yy, w: cw, h: hh }); yy += hh; }); R = { x: R.x + cw, y: R.y, w: R.w - cw, h: R.h }; }
      else { const ch = t / R.w; let xx = R.x; row.forEach((z) => { const ww = z.a / ch; out.push({ s: z.s, x: xx, y: R.y, w: ww, h: ch }); xx += ww; }); R = { x: R.x, y: R.y + ch, w: R.w, h: R.h - ch }; }
      rest = rest.slice(i);
    }
    box.innerHTML = out.map((c) => `<button type="button" data-sel="${esc(c.s.name)}" title="${esc(c.s.name)}: ~${c.s.tok} tok" style="left:${c.x}px;top:${c.y}px;width:${c.w}px;height:${c.h}px;background:color-mix(in srgb,${tcol(c.s.type)} ${dropped.has(c.s.name) ? 20 : 48}%,var(--p1))">${c.w > 54 && c.h > 24 ? `<span class="tl">${esc(c.s.name)}</span><small>~${c.s.tok} tok</small>` : ''}</button>`).join('');
    box.querySelectorAll('[data-sel]').forEach((b) => { b.onclick = () => select(b.dataset.sel, true); });
  };
  mount(box, draw);
  document.querySelectorAll('.rw[data-sel]').forEach((b) => { b.onclick = () => select(b.dataset.sel, true); });
}

/* ---------- view: inventory ---------- */
function vInventory() {
  const cols = [['name', 'Entry'], ['type', 'Type'], ['area', 'Area', 0, 1], ['lines', 'Body', 1], ['tok', 'Listing', 1], ['refs', 'Refs', 1], ['chk', 'Checks', 1], ['links', 'Links', 1, 1], ['seen', 'Traces', 1, 1]];
  const key = { name: (s) => s.name, type: (s) => TORDER.indexOf(s.type), area: (s) => AREAS.indexOf(s.domain), lines: (s) => s.lines, tok: (s) => s.tok, refs: (s) => s.references.length, chk: (s) => s.checks.length, links: (s) => s.out.length + s.in.length, seen: (s) => heat[s.name] || 0 }[S.isort];
  const rows = [...ALL].sort((a, b) => { const x = key(a), y = key(b); return (x < y ? -1 : x > y ? 1 : 0) * S.idir || a.name.localeCompare(b.name); });
  return head(`${ROOT} › inventory`, `${ALL.length} entries: ${typeN.skill} skills, ${kbN} knowledge, ${refTotal} reference files`,
    `Type is read only from each SKILL.md <code>metadata.kind</code> (skill | runbook | gotcha | guide | map | reference)${typeN.unset ? `; ${typeN.unset} of ${ALL.length} have none yet and show as Unclassified` : ''}. Area is the library/ folder; always-on entries show as Core.`,
    [[k1(ALL.reduce((a, s) => a + s.lines, 0)), 'body lines'], [fmt(USE.total), 'logged uses']])
    + `<div class="bodyp"><div class="card scroll"><table class="inv"><thead><tr>${cols.map(([k, l, r, hm]) => `<th class="${r ? 'r' : ''} ${hm ? 'hm' : ''} ${S.isort === k ? 'on' : ''}"><button type="button" data-sort="${k}">${l}${S.isort === k ? (S.idir > 0 ? ' ↑' : ' ↓') : ''}</button></th>`).join('')}</tr></thead><tbody>
      ${rows.map((s) => `<tr class="hit" data-sel="${esc(s.name)}"><td class="mn">${glyph(s.type)} ${esc(s.name)}</td><td>${typeTag(s)}${s.typeSrc === 'inferred' ? '' : ''}</td><td class="hm">${esc(s.domain)}</td><td class="r mn ${s.lines > RULE ? 'w' : ''}">${fmt(s.lines)}</td><td class="r mn">~${s.tok}</td><td class="r mn">${s.references.length || ''}</td><td class="r mn w" title="${esc(s.checks.join('\n'))}">${s.checks.length || ''}</td><td class="r mn hm">${s.out.length + s.in.length || ''}</td><td class="r mn hm">${heat[s.name] || ''}</td></tr>`).join('')}
    </tbody></table></div>
    <h2 class="h2">Knowledge files: references/</h2><p class="sub2">${refTotal} files across ${ALL.filter((s) => s.references.length).length} entries, loaded only when a step asks for them.</p>
    <div class="card scroll"><table class="inv"><thead><tr><th>File</th><th>Belongs to</th><th class="hm">Type</th></tr></thead><tbody>
      ${ALL.filter((s) => s.references.length).flatMap((s) => s.references.map((f) => `<tr class="hit" data-sel="${esc(s.name)}"><td class="mn">references/${esc(f)}</td><td class="mn">${esc(s.name)}</td><td class="hm">${typeTag(s)}</td></tr>`)).join('')}
    </tbody></table></div>
    <div class="blind"><h3>Not shown here</h3><ul>
      ${BABY ? `<li>${TOTAL - ALL.length} entries hidden by baby mode (${k1(CTX.total_tokens_est - pubTok)} tok of listing); press B</li>` : ''}
      <li>knowledge kept outside skill folders, and the contents and sizes of reference files</li>
      <li>usage hook: ${fmt(USE.total)} events so far. Traces: transcripts from one machine only (CC_PROJECTS)</li><li>created/updated dates: ${ALL.filter((s) => s.updated).length} of ${ALL.length} entries have one</li></ul></div></div>`;
}
function bindInventory() {
  document.querySelectorAll('[data-sort]').forEach((b) => { b.onclick = () => { const k = b.dataset.sort; if (S.isort === k) S.idir *= -1; else { S.isort = k; S.idir = ['name', 'type', 'area'].includes(k) ? 1 : -1; } paint(); }; });
  document.querySelectorAll('tr[data-sel]').forEach((r) => { r.onclick = () => select(r.dataset.sel, true); });
}

/* ---------- explorer ---------- */
function drawExplorer() {
  const q = S.exq.trim().toLowerCase();
  const hit = (s) => !q || s.hay.includes(q) || s.references.some((f) => f.toLowerCase().includes(q));
  const entry = (s) => `<details class="in2" ${q || S.sel === s.name ? 'open' : ''}><summary class="tr ${S.sel === s.name ? 'on' : ''}" data-sel="${esc(s.name)}"><span class="tw">›</span>${glyph(s.type)}<span class="nm2">${esc(s.name)}</span>${s.mines.length ? `<span class="q g">▲${s.mines.length}</span>` : ''}<span class="q ${s.lines > RULE ? 'w' : ''}">${k1(s.lines)}</span></summary>
      <div class="tr file md in3"><span class="tw"></span>SKILL.md<span class="q" style="margin-left:auto">~${s.tok} tok</span></div>
      ${s.references.map((f) => `<div class="tr file in3"><span class="tw"></span>references/${esc(f)}</div>`).join('')}</details>`;
  const op = (k) => (q || S.exOpen[k] !== false ? 'open' : '');
  const grp = (label, list, cls, k) => list.length ? `<details class="${cls}" data-k="${k}" ${op(k)}><summary class="tr gh"><span class="tw">›</span><span class="nm2">${label}</span><span class="q">${list.length}</span></summary>${list.map(entry).join('')}</details>` : '';
  const sk = ALL.filter((s) => s.type === 'skill' && hit(s));
  const kb = ['runbook', 'gotcha', 'guide', 'map', 'reference', 'unset'].map((t) => [t, ALL.filter((s) => s.type === t && hit(s))]);
  const kbn = kb.reduce((a, [, l]) => a + l.length, 0);
  $('exn').textContent = sk.length + kbn + '/' + ALL.length;
  $('tree-ex').innerHTML = `<details data-k="skills" ${op('skills')}><summary class="tr gh top"><span class="tw">›</span>${glyph('skill')}<span class="nm2">Skills, tasks to run</span><span class="q">${sk.length}</span></summary>${sk.map(entry).join('').replace(/class="in2"/g, 'class="in1"').replace(/in3/g, 'in2')}</details>
    <details data-k="kb" ${op('kb')}><summary class="tr gh top"><span class="tw">›</span>${glyph(typeN.unset === ALL.length ? 'unset' : 'map')}<span class="nm2">${typeN.unset === ALL.length ? 'Not yet classified' : typeN.unset ? 'Knowledge and unclassified' : 'Knowledge, for the agent'}</span><span class="q">${kbn}</span></summary>${kb.map(([t, l]) => grp(TYPES[t].plural, l, 'in1', t)).join('')}</details>
    ${sk.length + kbn ? '' : '<div class="tr file">no match</div>'}`;
  $('tree-ex').querySelectorAll('details[data-k]').forEach((d) => d.addEventListener('toggle', () => { if (!q) S.exOpen[d.dataset.k] = d.open; }));
  $('tree-ex').querySelectorAll('summary[data-sel]').forEach((el) => el.addEventListener('click', (e) => { e.preventDefault(); select(S.sel === el.dataset.sel ? null : el.dataset.sel, false); }));
}

/* ---------- inspector ---------- */
function richInline(t) {
  let h = esc(t).replace(/⚠️\s*/g, '');
  h = h.replace(/\[\[([^\]]+)\]\]/g, (m, n) => (byName[n] ? `<button type="button" class="lnk" data-sel="${n}">${n}</button>` : `<span class="num">${n}</span>`));
  h = h.replace(/`([^`]+)`/g, '<code>$1</code>');
  h = h.replace(/&quot;([^&]{2,80}?)&quot;/g, '<q>$1</q>');
  return h.replace(/(PR #\d+|#\d{3,5}|\b\d{4}-\d{2}-\d{2}\b)/g, '<span class="num">$1</span>');
}
function drawInspector() {
  const s = byName[S.sel];
  $('ins-t').textContent = s ? (s.type === 'skill' ? 'Skill' : s.type === 'unset' ? 'Unclassified' : 'Knowledge') : 'Overview';
  if (!s) {
    $('ins-b').innerHTML = `<div class="ovw"><h2>${ROOT}</h2><p>Two kinds of entries live here, and the agent should treat them differently:</p>
      ${TORDER.map((t) => `<div class="tdef">${glyph(t, 10)}<div><b>${TYPES[t].plural} · ${typeN[t]}</b><span>${TYPES[t].blurb}</span></div></div>`).join('')}
      <dl class="kvs"><dt>Shown</dt><dd>${ALL.length} of ${TOTAL}</dd><dt>Reference files</dt><dd>${refTotal}</dd><dt>Cross-links</dt><dd>${linkPairs}</dd><dt>Listing cost</dt><dd class="${ratio > 1 ? 'w' : ''}">${fmt(CTX.total_tokens_est)} / ${fmt(CTX.budget_tokens)} tok</dd><dt>Traces</dt><dd>${TRACES.length} sessions</dd><dt>Baby mode</dt><dd>${BABY ? 'on, press B' : 'off, press B'}</dd><dt>Generated</dt><dd>${esc(META.generated_at || '')}</dd></dl></div>`;
    return;
  }
  const both = s.out.filter((n) => s.in.includes(n));
  const chip = (n, lab) => `<button type="button" class="chb" data-sel="${esc(n)}">${glyph(byName[n].type)} ${esc(n)}<small>${both.includes(n) ? 'both ways' : lab}</small></button>`;
  const inTr = TRACES.map((t, i) => [t, i]).filter(([t]) => t.events.some((e) => e.node === s.name));
  const body = s.description.split(/\s*⚠️\s*/)[0];
  $('ins-b').innerHTML = `<div class="tags">${typeTag(s)}<span>${esc(s.domain)}</span><span class="dimf">${s.typeSrc}</span></div>
    <h2>${esc(s.name)}</h2>
    <p class="role">${s.type === 'unset' ? 'No <code>kind:</code> in its frontmatter yet, so this view does not say whether Claude runs it or consults it.' : s.type === 'skill' ? 'Run it: Claude executes this as a task when asked.' : `Consult it: knowledge the agent reads ${s.type === 'runbook' ? 'to diagnose a matching ticket' : s.type === 'gotcha' ? 'before acting, to avoid known traps' : 'to understand how the system is wired'}.`}</p>
    ${s.checks.length ? `<div class="sec2">Checks (${s.checks.length})</div><ul class="chk">${s.checks.map((c) => `<li>${esc(c)}</li>`).join('')}</ul>` : ''}
    ${s.trig.length ? `<div class="sec2">${s.type === 'skill' ? 'Invoke with' : 'Quoted phrases that lead here'}</div><div class="trg">${s.trig.slice(0, 8).map((t) => `<span>${esc(t)}</span>`).join('')}</div>` : ''}
    <div class="sec2">Description (in the listing)</div><div class="desc"><p>${richInline(body)}</p></div>
    <dl class="kvs"><dt>Path</dt><dd>${esc(s.path)}</dd><dt>Body</dt><dd class="${s.lines > RULE ? 'w' : ''}">${fmt(s.lines)} lines${s.lines > RULE ? ` (${(s.lines / RULE).toFixed(1)}× rule)` : ''}</dd>
      <dt>Listing</dt><dd>~${s.tok} tok${dropped.has(s.name) ? ', dropped first' : ', kept'}</dd><dt>Tier</dt><dd>${esc(s.tier)}</dd><dt>Uses</dt><dd>${fmt(s.usage.total)}</dd></dl>
    <div class="sec2">references/ (${s.references.length})</div>${s.references.length ? `<ul class="files">${s.references.map((f) => `<li>${esc(f)}</li>`).join('')}</ul>` : '<p class="dimf sm2">none</p>'}
    <div class="sec2">Links</div>${s.out.length || s.in.length ? `<div class="chs">${s.out.map((n) => chip(n, 'links to')).join('')}${s.in.filter((n) => !both.includes(n)).map((n) => chip(n, 'links here')).join('')}</div>` : '<p class="dimf sm2">none among entries shown</p>'}
    <div class="sec2">In traces (${inTr.length})</div>${inTr.length ? `<div class="chs">${inTr.map(([t, i]) => `<button type="button" class="chb" data-trace="${i}">${esc(t.task.slice(0, 44))}${t.task.length > 44 ? '…' : ''}</button>`).join('')}</div>` : '<p class="dimf sm2">not visited in any session yet</p>'}`;
  $('ins-b').querySelectorAll('[data-sel]').forEach((b) => { b.onclick = () => select(b.dataset.sel, true); });
  $('ins-b').querySelectorAll('[data-trace]').forEach((b) => { b.onclick = () => { S.trace = +b.dataset.trace; S.step = 999; go('traces'); }; });
}

/* ---------- shell ---------- */
function tip(html, x, y) {
  const t = $('tipx');
  if (!html) { t.style.display = 'none'; return; }
  t.innerHTML = html; t.style.display = 'block';
  const r = t.getBoundingClientRect();
  t.style.left = Math.min(x + 14, innerWidth - r.width - 8) + 'px';
  t.style.top = Math.min(y + 14, innerHeight - r.height - 8) + 'px';
}
function paint() {
  stop();
  document.querySelectorAll('.tabs a').forEach((a) => a.setAttribute('aria-current', a.dataset.v === S.view ? 'page' : 'false'));
  document.body.classList.toggle('mapmode', S.view === 'map');
  $('ed').innerHTML = { map: vMap, traces: vTraces, context: vContext, inventory: vInventory }[S.view]();
  ({ map: bindMap, traces: bindTraces, context: bindContext, inventory: bindInventory })[S.view]();
  $('ed').scrollTop = 0;
}
function go(v) { if (location.hash === '#' + v) { S.view = v; paint(); } else location.hash = v; }
function select(n, openPanel) {
  S.sel = n; save();
  drawExplorer(); drawInspector();
  const mapm = S.view === 'map';
  if (n && openPanel !== false && (mapm || innerWidth <= 1180)) $('ins').classList.add('open');
  if (mapm) { drawMap(); if (n && openPanel === false) focusNode(n); else if (n) ensureVisible(n); }
  if (innerWidth <= 820) $('ex').classList.remove('open');
  $('scrimx').classList.toggle('open', (!mapm || innerWidth <= 820) && innerWidth <= 1180 && ($('ins').classList.contains('open') || $('ex').classList.contains('open')));
  syncPanelBtns();
}
function closePanels() { $('ins').classList.remove('open'); $('ex').classList.remove('open'); $('scrimx').classList.remove('open'); syncPanelBtns(); }
function route() { const h = location.hash.slice(1); closePanels(); S.view = VIEWS.includes(h) ? h : 'map'; paint(); }

{ const ph = document.querySelector('.ex .ph'); if (ph) { const x = document.createElement('button'); x.type = 'button'; x.className = 'ib x exx'; x.textContent = 'Close'; x.onclick = () => { $('ex').classList.remove('open'); $('scrimx').classList.toggle('open', $('ins').classList.contains('open') && innerWidth <= 1180 && S.view !== 'map'); syncPanelBtns(); }; ph.appendChild(x); } }
{ const bi = document.querySelector('.tb .brand i'); if (bi) bi.outerHTML = LOGO; }
{ const ic = document.createElement('link'); ic.rel = 'icon'; ic.type = 'image/svg+xml'; ic.href = 'data:image/svg+xml,' + encodeURIComponent(LOGO.replace('width="22" height="22" ', 'xmlns="http://www.w3.org/2000/svg" ')); document.head.appendChild(ic); }
$('sb').innerHTML = `<span class="rm">${window.__LIVE ? 'live' : 'snapshot ' + esc(snapDate)} · ${esc((META.generated_at || '').slice(11, 16))}Z${BABY ? ' · baby mode' : ''}</span><span>■ ${typeN.skill} skills</span><span>● ${kbN} knowledge</span><span class="hide">${refTotal} refs</span><span>◌ ${typeN.unset} unclassified</span><span class="${ratio > 1 ? 'w' : ''}">listing ${fmt(CTX.total_tokens_est)}/${fmt(CTX.budget_tokens)} tok</span><span class="hide">${TRACES.length} traces</span>`;
const bb = $('baby');
if (bb) { bb.textContent = BABY ? 'Baby mode: on' : 'Baby mode: off'; bb.classList.toggle('on', BABY); bb.onclick = () => toggleBaby(); }
function toggleBaby() { try { localStorage.setItem('skills-baby', BABY ? 'off' : 'on'); } catch (e) { /* ignore */ } location.reload(); }
$('exq').oninput = (e) => { S.exq = e.target.value; drawExplorer(); };
$('ins-x').onclick = () => { $('ins').classList.remove('open'); $('scrimx').classList.toggle('open', $('ex').classList.contains('open') && innerWidth <= 820); syncPanelBtns(); };
$('scrimx').onclick = closePanels;
$('btn-ex').onclick = () => { $('ex').classList.toggle('open'); $('scrimx').classList.toggle('open', $('ex').classList.contains('open')); };
document.addEventListener('keydown', (e) => {
  const typing = /input|select|textarea|button|^a$/i.test(document.activeElement.tagName);
  if (e.key === 'Escape') { if ($('ins').classList.contains('open') || $('ex').classList.contains('open')) closePanels(); else if (S.sel) select(null); return; }
  if (typing) return;
  if ((e.key === 'b' || e.key === 'B') && !e.metaKey && !e.ctrlKey && !e.altKey) { toggleBaby(); return; }
  if (S.view === 'map' && MAP && !e.metaKey && !e.ctrlKey) {
    const c = $('mapc'), cx = c.clientWidth / 2, cy = c.clientHeight / 2, pan = { ArrowLeft: [80, 0], ArrowRight: [-80, 0], ArrowUp: [0, 80], ArrowDown: [0, -80] }[e.key];
    if (e.key === '+' || e.key === '=') zoomAt(cx, cy, 1.25);
    else if (e.key === '-' || e.key === '_') zoomAt(cx, cy, 0.8);
    else if (e.key === '0' || e.key === 'f') fitTo(MAP.bbox, true);
    else if (e.key === '/') { e.preventDefault(); $('mapq').focus(); }
    else if (pan && !(document.activeElement.closest && document.activeElement.closest('svg'))) { e.preventDefault(); CAM.x += pan[0]; CAM.y += pan[1]; applyCam(); }
  }
  if (S.view === 'traces' && (e.key === 'ArrowRight' || e.key === 'ArrowLeft')) { e.preventDefault(); stepCtl(e.key === 'ArrowRight' ? 'next' : 'prev'); }
  if (S.view === 'traces' && e.key === ' ') { e.preventDefault(); stepCtl('play'); }
});
addEventListener('hashchange', route);
window.addEventListener('resize', () => { if (S.view === 'traces' && S.td) { try { drawCtx(); } catch (e) { /* ignore */ } } });
drawExplorer(); drawInspector(); route();
}
