import { useState } from 'react';
import { DoeEditor } from '../src/doe/DoeEditor';
import { newDesign } from '../src/doe/documents';
import type { generate } from '../src/doe/design';

export function DoeEditorHarness({ create }: { create: (d: ReturnType<typeof generate>) => Promise<void> }) {
  const [doc, setDoc] = useState(() => newDesign([]));
  return <div className="main-area" style={{ height: '100vh' }}>
    <DoeEditor document={doc} rename={name => setDoc({ ...doc, name })} change={options => setDoc({ ...doc, options })} readOnly={false} create={create} />
  </div>;
}
