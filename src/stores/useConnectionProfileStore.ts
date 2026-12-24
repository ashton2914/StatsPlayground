import { create } from "zustand";

import { dataLinkService } from "@/services/dataLinkService";
import type { ConnectionProfile, ProfileWrite } from "@/types/dataLink";

export function connectionProfileError(error: unknown): string {
  if (error && typeof error === "object" && "message" in error && typeof error.message === "string") return error.message;
  return String(error);
}

interface ConnectionProfileState {
  profiles: ConnectionProfile[];
  windows: boolean;
  loading: boolean;
  error: string | null;
  load: () => Promise<void>;
  save: (profile: ProfileWrite) => Promise<ConnectionProfile>;
  remove: (profile: ConnectionProfile) => Promise<void>;
}

let metadataRevision = 0;
export const useConnectionProfileStore = create<ConnectionProfileState>((set) => ({
  profiles: [], windows: false, loading: false, error: null,
  load: async () => {
    const revision = ++metadataRevision;
    set({ loading: true, error: null });
    try {
      const [profiles, windows] = await Promise.all([
        dataLinkService.listConnectionProfiles(), dataLinkService.connectionStorageCapabilities(),
      ]);
      if (revision === metadataRevision) set({ profiles, windows });
    } catch (error) {
      if (revision === metadataRevision) set({ error: connectionProfileError(error) });
    } finally { if (revision === metadataRevision) set({ loading: false }); }
  },
  save: async (input) => {
    const profile = await dataLinkService.saveConnectionProfile(input);
    ++metadataRevision;
    set((state) => ({ error: null, loading: false, profiles: [...state.profiles.filter(({ id }) => id !== profile.id), profile] }));
    return profile;
  },
  remove: async (profile) => {
    await dataLinkService.deleteConnectionProfile(profile.id, profile.revision);
    ++metadataRevision;
    set((state) => ({ error: null, loading: false, profiles: state.profiles.filter(({ id }) => id !== profile.id) }));
  },
}));
