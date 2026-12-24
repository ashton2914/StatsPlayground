import { create } from "zustand";

import { assertEngineeringContextResponse, engineeringContextService } from "@/services/engineeringContextService";
import type { EngineeringContext, EngineeringContextEditRequest, EngineeringContextRequest } from "@/types/engineeringContext";

interface EngineeringContextState {
  scope: object | null;
  request: EngineeringContextRequest | null;
  data: EngineeringContext | null;
  status: "idle" | "loading" | "ready" | "error";
  error: string | null;
  saving: boolean;
  saveError: string | null;
  load: (scope: object, request: EngineeringContextRequest) => Promise<void>;
  clear: () => void;
  save: (scope: object, edit: EngineeringContextEditRequest) => Promise<boolean>;
}

export function createEngineeringContextStore(read = engineeringContextService.read, write = engineeringContextService.save) {
  let sequence = 0;
  return create<EngineeringContextState>((set, get) => ({
    scope: null, request: null, data: null, status: "idle", error: null, saving: false, saveError: null,
    clear: () => {
      sequence++;
      set({ scope: null, request: null, data: null, status: "idle", error: null, saving: false, saveError: null });
    },
    load: async (scope, request) => {
      const current = ++sequence;
      set({ scope, request, data: null, status: "loading", error: null, saving: false, saveError: null });
      try {
        const data = await read(request);
        assertEngineeringContextResponse(data, request);
        if (current === sequence) set({ data, status: "ready" });
      } catch (error) {
        if (current === sequence) set({ data: null, status: "error", error: String(error) });
      }
    },
    save: async (scope, edit) => {
      if (get().scope !== scope || get().request !== edit.source || get().saving) return false;
      const current = ++sequence;
      set({ saving: true, saveError: null });
      try {
        const record = await write(edit);
        if (sequence !== current) return false;
        set(state => ({ data: state.data ? { ...state.data, manualValues: {
          ...state.data.manualValues, [edit.contextId]: record,
        } } : null, saving: false }));
        return true;
      } catch (error) {
        if (sequence === current) set({ saving: false, saveError: String(error) });
        return false;
      }
    },
  }));
}
