// The Comprehensive Rules text (src/lib/assets/cr.txt, copied from docs/cr by scripts/web.sh),
// fetched once when a rule reference is first opened.
import crUrl from './assets/cr.txt?url';

let rules: Promise<Map<string, string>> | null = null;

function load(): Promise<Map<string, string>> {
  rules ??= fetch(crUrl)
    .then((r) => (r.ok ? r.text() : ''))
    .then((t) => {
      const m = new Map<string, string>();
      for (const line of t.split('\n')) {
        const id = /^(\d{3}(?:\.\d+[a-z]?)?)\.? /.exec(line)?.[1];
        if (id && !m.has(id)) m.set(id, line.trim());
      }
      return m;
    })
    .catch(() => new Map());
  return rules;
}

/** Every rule's text by number (the coverage page lists them). */
export const ruleMap = load;

/** A rule's text; a heading ("701.27. Transform") also gets its first sub-rule. */
export async function ruleText(id: string): Promise<string> {
  const m = await load();
  const t = m.get(id);
  if (!t) return `Rule ${id} isn't in the rules text.`;
  if (t.length < 60) {
    const sub = m.get(`${id}a`) ?? m.get(`${id}.1`);
    if (sub) return `${t}\n${sub}`;
  }
  return t;
}
