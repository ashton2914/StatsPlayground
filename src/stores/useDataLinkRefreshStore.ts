import { create } from "zustand";
import { applicationRuntime } from "@/applicationCommands/applicationRuntime";
import type { ApplicationCommandRuntime } from "@/applicationCommands/runtime";
import type { ApplicationCommand, ApplicationCommandRegistry } from "@/applicationCommands/types";
import { useProjectStore } from "@/stores/useProjectStore";
import type { DataLinkRefreshOutcome } from "@/types/dataLink";

interface RefreshState {
  busy: boolean;
  progress: number;
  outcomes: DataLinkRefreshOutcome[];
  names: Record<string, string>;
  error: string | null;
  run(tableId?: string): Promise<DataLinkRefreshOutcome[]>;
  cancel(): void;
  reset(): void;
}

export function createDataLinkRefreshStore(
  runtime: Pick<ApplicationCommandRuntime<ApplicationCommandRegistry>, "execute" | "cancel">,
  getOwner: () => object | null,
) {
  let controller: AbortController | null = null;
  return create<RefreshState>((set, get) => ({
    busy:false, progress:0, outcomes:[], names:{}, error:null,
    cancel: () => controller?.abort(),
    reset: () => {
      controller?.abort();
      controller = null;
      set({busy:false,progress:0,outcomes:[],names:{},error:null});
    },
    async run(tableId) {
      if (get().busy) return [];
      const owner = getOwner();
      if (!owner) return [];
      const abort = new AbortController();
      controller = abort;
      set({busy:true,progress:0,outcomes:[],error:null});
      try {
        const snapshot = await runtime.execute({type:"dataLink.list",input:{}}, {kind:"ui"}, {signal:abort.signal});
        if (controller !== abort || getOwner() !== owner || abort.signal.aborted) return [];
        set({names:Object.fromEntries(snapshot.data.items.map(item => [item.tableId, item.name]))});
        const item = tableId ? snapshot.data.items.find(item => item.tableId === tableId) : undefined;
        if (tableId && !item) throw new Error("Saved DataLink was not found");
        const command: ApplicationCommand<ApplicationCommandRegistry, "dataLink.refresh" | "dataLink.refreshAll"> = item
          ? {type:"dataLink.refresh" as const, input:{tableId:item.tableId,expectedLinkRevision:item.linkRevision,expectedGeneration:item.generation},
            control:{expectedProjectRevision:snapshot.data.projectRevision}}
          : {type:"dataLink.refreshAll" as const,input:{},control:{expectedProjectRevision:snapshot.data.projectRevision}};
        const result = await runtime.execute(command, {kind:"ui"}, {
          signal:abort.signal,
          onProgress: progress => {if (controller === abort && getOwner() === owner) set({progress:progress.percent ?? 0});},
        });
        if (controller !== abort || getOwner() !== owner) return [];
        const outcomes = "outcomes" in result.data ? result.data.outcomes : [result.data];
        set({outcomes,progress:100});
        return outcomes;
      } catch (error) {
        if (controller === abort && getOwner() === owner) set({error:error instanceof Error ? error.message : String(error)});
        return [];
      } finally {
        if (controller === abort) {
          controller = null;
          set(getOwner() === owner ? {busy:false} : {busy:false,outcomes:[],names:{},error:null,progress:0});
        }
      }
    },
  }));
}

export const useDataLinkRefreshStore = createDataLinkRefreshStore(applicationRuntime, () => useProjectStore.getState().persistence);
useProjectStore.subscribe((state, previous) => {
  if (state.persistence !== previous.persistence) useDataLinkRefreshStore.getState().reset();
});
