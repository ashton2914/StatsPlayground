import { defaults, methods } from './design';

export const DOE_DOCUMENTS = "doeDocuments";
export interface DoeDocument {
  id: string;
  name: string;
  options: typeof defaults;
}

export function newDesign(items: DoeDocument[]): DoeDocument {
  const names = new Set(items.map(item => item.name.toLowerCase()));
  let n = 1;
  while (names.has('doe ' + n)) n++;
  return { id: crypto.randomUUID(), name: 'DOE ' + n, options: { ...defaults } };
}

// Empty number fields survive a JSON round trip as null.
export function readDesigns(value: unknown): DoeDocument[] {
  if (value == null) return [];
  if (!Array.isArray(value)) throw Error("project_doe_invalid");
  const ids = new Set<string>();
  return value.map(doc => {
    if (!doc || typeof doc.id !== 'string' || ids.has(doc.id) ||
        typeof doc.name !== 'string' || !doc.name.trim() ||
        !methods.includes(doc.options?.method) || typeof doc.options.factors !== 'string') {
      throw Error("project_doe_invalid");
    }
    ids.add(doc.id);
    const options = { ...defaults, ...doc.options };
    for (const [key, fallback] of Object.entries(defaults)) {
      if (typeof fallback === 'number' && options[key] === null) options[key] = NaN;
      if (typeof options[key] !== typeof fallback) throw Error("project_doe_invalid");
    }
    return { id: doc.id, name: doc.name, options };
  });
}
