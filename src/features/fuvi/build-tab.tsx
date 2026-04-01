import { useEffect, useState } from "react";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Button } from "@/components/ui/button";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { useAppContext } from "@/store/app-context";
import { toErrorMessage } from "@/utils/helpers";
import {
  toFuviBuildPreview,
  type BuildPayload,
  type BuildTargetMode,
} from "@/services/music-manager";

type BuildFormState = {
  deezerPlaylistId: string;
  targetMode: BuildTargetMode;
  targetPlaylistId: string;
  newPlaylistName: string;
};

type BuildPending = {
  payload: BuildPayload;
  preview: NonNullable<ReturnType<typeof toFuviBuildPreview>>;
};

export function BuildTab() {
  const { deezerPlaylists, fuviPlaylists, actionBusy, runJob, setNotice } =
    useAppContext();

  const [form, setForm] = useState<BuildFormState>({
    deezerPlaylistId: "",
    targetMode: "existing",
    targetPlaylistId: "",
    newPlaylistName: "",
  });
  const [pending, setPending] = useState<BuildPending | null>(null);

  useEffect(() => {
    setForm((current) => {
      const hasDeezer = deezerPlaylists.some(
        (item) => item.id === current.deezerPlaylistId,
      );
      const hasFuvi = fuviPlaylists.some(
        (item) => item.id === current.targetPlaylistId,
      );
      const nextDeezer = hasDeezer ? current.deezerPlaylistId : "";
      const nextFuvi = hasFuvi ? current.targetPlaylistId : "";

      if (
        nextDeezer === current.deezerPlaylistId &&
        nextFuvi === current.targetPlaylistId
      ) {
        return current;
      }

      return {
        ...current,
        deezerPlaylistId: nextDeezer,
        targetPlaylistId: nextFuvi,
      };
    });
  }, [deezerPlaylists, fuviPlaylists]);

  const selectedDeezerPlaylist = deezerPlaylists.find(
    (p) => p.id === form.deezerPlaylistId,
  );
  const selectedFuviPlaylist = fuviPlaylists.find(
    (p) => p.id === form.targetPlaylistId,
  );

  const canRun =
    form.targetMode === "new"
      ? Boolean(form.deezerPlaylistId && form.newPlaylistName.trim())
      : Boolean(form.deezerPlaylistId && form.targetPlaylistId);

  async function handlePreviewSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setPending(null);

    if (!form.deezerPlaylistId) {
      setNotice({
        kind: "error",
        text: "Selectionne une playlist Deezer source.",
      });
      return;
    }

    if (form.targetMode === "new" && !form.newPlaylistName.trim()) {
      setNotice({
        kind: "error",
        text: "Saisis un nom de nouvelle playlist Fuvi.",
      });
      return;
    }

    if (form.targetMode === "existing" && !form.targetPlaylistId) {
      setNotice({
        kind: "error",
        text: "Selectionne une playlist Fuvi cible.",
      });
      return;
    }

    const payload: BuildPayload = {
      deezer_playlist_id: form.deezerPlaylistId,
      ...(form.targetMode === "new"
        ? { new_playlist_name: form.newPlaylistName.trim() }
        : { target_playlist_id: form.targetPlaylistId }),
    };

    try {
      const job = await runJob({
        action: "fuvi_build",
        payload: { ...payload, dry_run: true },
        actionLabel: "Deezer -> Fuvi (etat)",
      });

      const preview = toFuviBuildPreview(job.result);
      if (!preview) {
        setNotice({
          kind: "error",
          text: "Impossible de lire l'etat Deezer -> Fuvi.",
        });
        return;
      }

      setPending({ payload, preview });
      setNotice({
        kind: "info",
        text: "Etat Deezer -> Fuvi genere. Confirme ou annule.",
      });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleConfirm() {
    if (!pending) {
      return;
    }

    const payload = pending.payload;
    setPending(null);

    try {
      await runJob({
        action: "fuvi_build",
        payload: { ...payload, dry_run: false },
        actionLabel: "Deezer -> Fuvi (execution)",
      });
      setNotice({ kind: "info", text: "Ajout Deezer -> Fuvi termine." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Deezer vers Fuvi</CardTitle>
        <CardDescription>
          Copie les tracks Deezer vers une playlist Fuvi existante ou nouvelle.
        </CardDescription>
      </CardHeader>
      <CardContent>
        <form
          className="flex flex-col gap-5"
          onSubmit={(event) => void handlePreviewSubmit(event)}
        >
          <FieldGroup>
            <Field>
              <FieldLabel>Playlist Deezer source</FieldLabel>
              <Select
                value={form.deezerPlaylistId || null}
                onValueChange={(value) => {
                  setForm((current) => ({
                    ...current,
                    deezerPlaylistId: String(value ?? ""),
                  }));
                  setPending(null);
                }}
                disabled={actionBusy}
              >
                <SelectTrigger className="w-full">
                  <SelectValue placeholder="Selectionner une playlist Deezer">
                    {selectedDeezerPlaylist
                      ? `${selectedDeezerPlaylist.title} (${selectedDeezerPlaylist.tracks})`
                      : null}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    {deezerPlaylists.map((playlist) => (
                      <SelectItem key={playlist.id} value={playlist.id}>
                        {playlist.title} ({playlist.tracks})
                      </SelectItem>
                    ))}
                  </SelectGroup>
                </SelectContent>
              </Select>
            </Field>

            <Field>
              <FieldLabel>Mode de destination</FieldLabel>
              <ToggleGroup
                value={[form.targetMode]}
                onValueChange={(values) => {
                  const next = values[0];
                  if (next === "existing" || next === "new") {
                    setForm((current) => ({ ...current, targetMode: next }));
                    setPending(null);
                  }
                }}
                variant="outline"
                spacing={0}
              >
                <ToggleGroupItem value="existing">
                  Playlist existante
                </ToggleGroupItem>
                <ToggleGroupItem value="new">Nouvelle playlist</ToggleGroupItem>
              </ToggleGroup>
            </Field>

            {form.targetMode === "existing" ? (
              <Field>
                <FieldLabel>Playlist Fuvi cible</FieldLabel>
                <Select
                  value={form.targetPlaylistId || null}
                  onValueChange={(value) => {
                    setForm((current) => ({
                      ...current,
                      targetPlaylistId: String(value ?? ""),
                    }));
                    setPending(null);
                  }}
                  disabled={actionBusy}
                >
                  <SelectTrigger className="w-full">
                    <SelectValue placeholder="Selectionner une playlist Fuvi">
                      {selectedFuviPlaylist
                        ? `${selectedFuviPlaylist.title} (${selectedFuviPlaylist.tracks})`
                        : null}
                    </SelectValue>
                  </SelectTrigger>
                  <SelectContent>
                    <SelectGroup>
                      {fuviPlaylists.map((playlist) => (
                        <SelectItem key={playlist.id} value={playlist.id}>
                          {playlist.title} ({playlist.tracks})
                        </SelectItem>
                      ))}
                    </SelectGroup>
                  </SelectContent>
                </Select>
              </Field>
            ) : (
              <Field>
                <FieldLabel htmlFor="new-fuvi-playlist">
                  Nom de la nouvelle playlist
                </FieldLabel>
                <Input
                  id="new-fuvi-playlist"
                  value={form.newPlaylistName}
                  onChange={(event) => {
                    const nextName = event.currentTarget.value;
                    setForm((current) => ({
                      ...current,
                      newPlaylistName: nextName,
                    }));
                    setPending(null);
                  }}
                  placeholder="Ex: Mes Extended 2026"
                  disabled={actionBusy}
                />
              </Field>
            )}
          </FieldGroup>

          <Button type="submit" disabled={actionBusy || !canRun}>
            Lancer l'etat
          </Button>
        </form>

        {pending ? (
          <div className="mt-4 flex flex-col gap-3 rounded-lg border border-border bg-muted/30 p-3">
            <p className="text-sm">
              Source: <strong>{pending.preview.source_tracks}</strong> |
              Ajoutables: <strong>{pending.preview.addable}</strong> | Deja
              presentes: <strong>{pending.preview.already_present}</strong> |
              Introuvables: <strong>{pending.preview.not_found}</strong>
            </p>
            <div className="flex flex-wrap items-center gap-2">
              <Button
                variant="destructive"
                type="button"
                onClick={() => void handleConfirm()}
                disabled={actionBusy}
              >
                Confirmer transfert
              </Button>
              <Button
                variant="outline"
                type="button"
                onClick={() => setPending(null)}
                disabled={actionBusy}
              >
                Annuler
              </Button>
            </div>
          </div>
        ) : null}
      </CardContent>
    </Card>
  );
}
