import { useEffect, useMemo, useRef, useState } from 'react';
import { emitProjectRecordMutation } from '@/projectPersistence/recordMutations';
import { useProjectCatalogStore } from '@/stores/useProjectCatalogStore';
import { useProjectStore } from '@/stores/useProjectStore';
import { DOE_DOCUMENTS, newDesign, readDesigns, type DoeDocument } from './documents';

export function useDoeDocuments() {
  const owner = useProjectStore(s => s.persistence);
  const project = useProjectStore(s => s.project);
  const epoch = useProjectCatalogStore(s => s.epoch);
  const setting = useProjectCatalogStore(s => s.settings[DOE_DOCUMENTS]);
  const persisted = useMemo(() => readDesigns(setting?.record?.value), [setting?.record]);
  const session = owner ?? project?.createdAt;
  const [local, setLocal] = useState<{ session: typeof session; items: DoeDocument[] }>();
  const latest = useRef(local);
  const items = local && local.session === session ? local.items : persisted;

  function load() {
    return useProjectCatalogStore.getState().ensureSetting(DOE_DOCUMENTS);
  }
  useEffect(() => {
    if (owner && epoch === owner.snapshot().epoch) void load().catch(() => undefined);
  }, [owner, epoch]);

  function write(transform: (docs: DoeDocument[]) => DoeDocument[]) {
    const current = useProjectStore.getState();
    if (current.readOnly || current.persistence !== owner ||
        (owner ? owner.snapshot().epoch !== epoch : current.project?.createdAt !== session)) return;
    const snapshot = latest.current;
    const value = useProjectCatalogStore.getState().settings[DOE_DOCUMENTS]?.record?.value;
    const next = transform(snapshot && snapshot.session === session ? snapshot.items : readDesigns(value));
    if (owner) {
      const records = next.map(doc => ({
        ...doc, options: Object.fromEntries(Object.entries(doc.options).map(([k, v]) => [k, Number.isNaN(v) ? null : v])),
      }));
      emitProjectRecordMutation({ kind: 'settings', settings: [{ key: DOE_DOCUMENTS, value: records }] });
    }
    latest.current = { session, items: next };
    setLocal(latest.current);
  }

  async function add() {
    if (owner && !latest.current) await load();
    let created: DoeDocument | undefined;
    write(docs => {
      created = newDesign(docs);
      return [created, ...docs];
    });
    return created;
  }
  return { items, add, write, load, failed: setting?.status === 'error' };
}
