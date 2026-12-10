import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { dataLinkService } from "@/services/dataLinkService";
import { connectionProfileError, useConnectionProfileStore } from "@/stores/useConnectionProfileStore";
import type { ConnectionCredentials, ConnectionDefinition, ConnectionProfile } from "@/types/dataLink";
import { validateServerConnection } from "@/utils/serverConnectionValidation";
import { sameServerConnectionDefinition } from "@/utils/serverConnectionDefaults";

interface Props {
  definition: ConnectionDefinition;
  credentials: ConnectionCredentials;
  disabled: boolean;
  refresh?: boolean;
  onApply: (profile: ConnectionProfile | undefined) => void;
  onStoredPassword: (enabled: boolean) => void;
}

export function ConnectionProfilePanel({ definition, credentials, disabled, refresh, onApply, onStoredPassword }: Props) {
  const { t } = useTranslation();
  const { profiles, windows, loading, error: loadError, load, save, remove } = useConnectionProfileStore();
  const profile = profiles.find(({ id }) => id === credentials.profileId);
  const [name, setName] = useState("");
  const [remember, setRemember] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => { void load(); }, [load]);
  useEffect(() => { setName(profile?.name ?? ""); setRemember(false); }, [profile?.id, profile?.name]);
  const missing = credentials.profileId && !loading && !profile;
  const matching = (candidate: ConnectionProfile) => candidate.username === credentials.username
    && sameServerConnectionDefinition(candidate.definition, definition);
  const run = async (action: () => Promise<void>) => {
    setBusy(true); setError(null);
    try { await action(); } catch (failure) { setError(connectionProfileError(failure)); }
    finally { setBusy(false); }
  };
  const invalid = Object.keys(validateServerConnection(definition, { ...credentials, password: "validation-only" })).length > 0;
  const locked = disabled || busy || loading;
  return <fieldset className="postgres-profile-panel" disabled={locked}
    aria-label={refresh ? t("postgresDataLink.connection") : undefined}>
    {!refresh && <legend>{t("connectionProfiles.title")}</legend>}
    <div className="postgres-connection-grid">
      <label>{t("connectionProfiles.saved")}
        <select aria-label={t("connectionProfiles.saved")} value={credentials.profileId ?? ""} onChange={(event) => {
          onApply(profiles.find(({ id }) => id === event.target.value)); setError(null);
        }}>
          <option value="">{t(refresh ? "connectionProfiles.projectSettings" : "connectionProfiles.embedded")}</option>
          {missing && <option value={credentials.profileId}>{t("connectionProfiles.missing")}</option>}
          {profiles.map((candidate) => <option key={candidate.id} value={candidate.id} disabled={refresh && !matching(candidate)}>{candidate.name}</option>)}
        </select>
      </label>
      {!refresh && <label>{t("connectionProfiles.name")}
        <input value={name} onChange={(event) => setName(event.target.value)} maxLength={128} />
      </label>}
    </div>
    {missing && <p role="status">{t("connectionProfiles.relink")}</p>}
    {!refresh && <div className="datalink-actions">
      <button type="button" disabled={locked || invalid || !name.trim()} onClick={() => void run(async () => {
        const saved = await save({ id: profile?.id, expectedRevision: profile?.revision, name, definition, username: credentials.username });
        if (remember) {
          if (!credentials.password) { onApply(saved); throw new Error(t("connectionProfiles.passwordRequired")); }
          try { await dataLinkService.saveConnectionProfilePassword(saved.id, saved.revision, credentials.password); }
          catch (failure) { onApply(saved); throw failure; }
        }
        onApply(saved);
      })}>{t("connectionProfiles.save")}</button>
      <button type="button" disabled={locked || !profile} onClick={() => void run(async () => {
        if (profile) { await remove(profile); onApply(undefined); }
      })}>{t("connectionProfiles.delete")}</button>
    </div>}
    {windows && definition.authenticationType === "usernamePassword" && (!refresh || profile) && <>
      {!refresh && <label><input type="checkbox" checked={remember} onChange={(event) => setRemember(event.target.checked)} />
        {t("connectionProfiles.remember")}</label>}
      <label><input type="checkbox" checked={Boolean(credentials.useStoredPassword)} disabled={locked || !profile || !matching(profile)}
        onChange={(event) => onStoredPassword(event.target.checked)} />{t("connectionProfiles.useStored")}</label>
      <button type="button" className={refresh ? "sp-dialog-btn" : undefined} disabled={locked || !profile} onClick={() => void run(async () => {
        if (profile) { await dataLinkService.removeConnectionProfilePassword(profile.id, profile.revision); onStoredPassword(false); }
      })}>{t("connectionProfiles.removePassword")}</button>
    </>}
    {!refresh && <p>{t("connectionProfiles.localNote")}</p>}
    {(error || loadError) && <p role="alert">{error ?? loadError} <button type="button" onClick={() => void load()}>{t("common.retry")}</button></p>}
  </fieldset>;
}
