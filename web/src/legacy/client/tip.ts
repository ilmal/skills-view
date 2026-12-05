/** The floating tooltip. Text only: the first line bold, the rest plain. */

export function tip(text: string | null, x = 0, y = 0): void {
  const t = document.getElementById('tip');
  if (!t) return;
  if (text === null || text === '') {
    t.hidden = true;
    t.classList.add('hidden');
    return;
  }
  const [head = '', ...rest] = text.split('\n');
  const b = document.createElement('b');
  b.textContent = head;
  const parts: Node[] = [b];
  for (const line of rest) parts.push(document.createElement('br'), document.createTextNode(line));
  t.replaceChildren(...parts);
  t.hidden = false;
  t.classList.remove('hidden');
  const r = t.getBoundingClientRect();
  t.style.left = `${String(Math.min(x + 14, innerWidth - r.width - 8))}px`;
  t.style.top = `${String(Math.min(y + 14, innerHeight - r.height - 8))}px`;
}
