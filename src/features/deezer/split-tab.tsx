import { useEffect, useMemo, useState } from "react";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  Field,
  FieldGroup,
  FieldLabel,
} from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Button } from "@/components/ui/button";
import { useAppContext } from "@/store/app-context";
import { toErrorMessage } from "@/utils/helpers";
import {
  toSplitPreview,
  getQuotaSummary,
  type SplitMode,
  type SplitPayload,
} from "@/services/music-manager";

type SplitFormState = {
  playlistId: string;
  prefix: string;
  mode: SplitMode;
};

type SplitPending = {
  payload: SplitPayload;
  preview: NonNullable<ReturnType<typeof toSplitPreview>>;
};

export function SplitTab() {
  const { deezerPlaylists, actionBusy, runJob, setNotice } = useAppContext();

  const [form, setForm] = useState<SplitFormState>({
    playlistId: "",
    prefix: "",
    mode: "year",
  });
  const [pending, setPending] = useState<SplitPending | null>(null);

  useEffect(() => {
    setForm((current) => {
      const hasCurrent = deezerPlaylists.some(
        (item) => item.id === current.playlistId,
      );
      const nextPlaylistId = hasCurrent ? current.playlistId : "";
      if (nextPlaylistId === current.playlistId) {
        return current;
      }
      return { ...current, playlistId: nextPlaylistId };
    });
  }, [deezerPlaylists]);

  const selectedDeezerPlaylist = deezerPlaylists.find(
    (p) => p.id === form.playlistId,
  );
  const modeLabel = form.mode === "decade" ? "Par decennie" : "Par annee";

  const targetsPreview = useMemo(
    () => (pending ? pending.preview.targets.slice(0, 8) : []),
    [pending],
  );

  const targetsRemaining = pending
    ? Math.max(pending.preview.targets.length - targetsPreview.length, 0)
    : 0;

  async function handlePreviewSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setPending(null);

    if (!form.playlistId) {
      setNotice({ kind: "error", text: "Selectionne une playlist Deezer." });
      return;
    }

    const payload: SplitPayload = {
      playlist_id: form.playlistId,
      prefix: form.prefix.trim(),
      mode: form.mode,
    };

    try {
      const job = await runJob({
        action: "deezer_split",
        payload: { ...payload, dry_run: true },
        actionLabel: "Split Deezer (etat)",
      });

      const preview = toSplitPreview(job.result);
      if (!preview) {
        setNotice({
          kind: "error",
          text: "Impossible de lire l'etat du split.",
        });
        return;
      }

      setPending({ payload, preview });
      setNotice({ kind: "info", text: "Etat split genere. Confirme ou annule." });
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
      const job = await runJob({
        action: "deezer_split",
        payload: { ...payload, dry_run: false },
        actionLabel: "Split Deezer (execution)",
      });

      const quota = getQuotaSummary(job.result);
      if (quota.exceeded) {
        setNotice({
          kind: "error",
          text: `Quota Deezer atteint: ${quota.skipped} playlists non creees. ${quota.message}`,
        });
        return;
      }

      setNotice({ kind: "info", text: "Split Deezer termine." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Split Deezer</CardTitle>
        <CardDescription>
          Decoupe une playlist source par annee ou par decennie.
        </CardDescription>
      </CardHeader>
      <CardContent>
        <form
          className="flex flex-col gap-5"
          onSubmit={(event) => void handlePreviewSubmit(event)}
        >
          <FieldGroup>
            <Field>
              <FieldLabel>Playlist source</FieldLabel>
              <Select
                value={form.playlistId || null}
                onValueChange={(value) => {
                  setForm((current) => ({
                    ...current,
                    playlistId: String(value ?? ""),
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
              <FieldLabel htmlFor="split-prefix">Prefix cible</FieldLabel>
              <Input
                id="split-prefix"
                value={form.prefix}
                onChange={(event) => {
                  const nextPrefix = event.currentTarget.value;
                  setForm((current) => ({
                    ...current,
                    prefix: nextPrefix,
                  }));
                  setPending(null);
                }}
                placeholder="Nom de base des playlists"
                disabled={actionBusy}
              />
            </Field>

            <Field>
              <FieldLabel>Mode de split</FieldLabel>
              <Select
                value={form.mode}
                onValueChange={(value) => {
                  const nextMode = value === "decade" ? "decade" : "year";
                  setForm((current) => ({ ...current, mode: nextMode }));
                  setPending(null);
                }}
                disabled={actionBusy}
              >
                <SelectTrigger className="w-full">
                  <SelectValue placeholder="Selectionner un mode">
                    {modeLabel}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    <SelectItem value="year">Par annee</SelectItem>
                    <SelectItem value="decade">Par decennie</SelectItem>
                  </SelectGroup>
                </SelectContent>
              </Select>
            </Field>
          </FieldGroup>

          <Button type="submit" disabled={actionBusy || !form.playlistId}>
            Lancer l'etat
          </Button>
        </form>

        {pending ? (
          <div className="mt-4 flex flex-col gap-3 rounded-lg border border-border bg-muted/30 p-3">
            <p className="text-sm">
              Groupes: <strong>{pending.preview.groups}</strong> | A creer:{" "}
              <strong>{pending.preview.new_playlists_needed}</strong> | Inconnues:{" "}
              <strong>{pending.preview.unknown_count}</strong>
            </p>
            <ScrollArea className="max-h-40 rounded-md border border-border bg-background">
              <ul className="flex flex-col gap-1 p-3 text-sm">
                {targetsPreview.map((target) => (
                  <li key={target.title}>
                    {target.title} - {target.tracks} titres -{" "}
                    {target.exists ? "existante" : "a creer"}
                  </li>
                ))}
              </ul>
            </ScrollArea>
            {targetsRemaining > 0 ? (
              <p className="text-sm text-muted-foreground">
                ... {targetsRemaining} autres cibles.
              </p>
            ) : null}
            <div className="flex flex-wrap items-center gap-2">
              <Button
                variant="destructive"
                type="button"
                onClick={() => void handleConfirm()}
                disabled={actionBusy}
              >
                Confirmer split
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
