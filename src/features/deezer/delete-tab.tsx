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
  FieldDescription,
  FieldGroup,
  FieldLabel,
} from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Checkbox } from "@/components/ui/checkbox";
import { Button } from "@/components/ui/button";
import { useAppContext } from "@/store/app-context";
import { toErrorMessage } from "@/utils/helpers";
import {
  toDeezerDeletePreview,
  toDeezerDeleteResult,
  type DeezerDeletePayload,
  type DeezerDeletePreview,
} from "@/services/music-manager";

type DeletePending = {
  payload: DeezerDeletePayload;
  preview: DeezerDeletePreview;
};

export function DeleteTab() {
  const { deezerPlaylists, actionBusy, runJob, setNotice } = useAppContext();

  const [query, setQuery] = useState("");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [pending, setPending] = useState<DeletePending | null>(null);

  useEffect(() => {
    setSelectedIds((current) => {
      const availableIds = new Set(deezerPlaylists.map((p) => p.id));
      const next = current.filter((id) => availableIds.has(id));
      return next.length === current.length ? current : next;
    });
  }, [deezerPlaylists]);

  const filteredPlaylists = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) {
      return deezerPlaylists;
    }
    return deezerPlaylists.filter(
      (p) =>
        p.title.toLowerCase().includes(q) || p.id.toLowerCase().includes(q),
    );
  }, [query, deezerPlaylists]);

  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  function toggleSelection(playlistId: string) {
    setSelectedIds((current) => {
      const exists = current.includes(playlistId);
      return exists
        ? current.filter((id) => id !== playlistId)
        : [...current, playlistId];
    });
    setPending(null);
  }

  function selectAll() {
    setSelectedIds((current) => {
      const next = new Set(current);
      for (const p of filteredPlaylists) {
        next.add(p.id);
      }
      return Array.from(next);
    });
    setPending(null);
  }

  function clearSelection() {
    setSelectedIds([]);
    setPending(null);
  }

  async function handlePreviewSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setPending(null);

    if (selectedIds.length === 0) {
      setNotice({
        kind: "error",
        text: "Selectionne au moins une playlist Deezer a supprimer.",
      });
      return;
    }

    const payload: DeezerDeletePayload = { playlist_ids: selectedIds };

    try {
      const job = await runJob({
        action: "deezer_delete",
        payload: { ...payload, dry_run: true },
        actionLabel: "Suppression Deezer (etat)",
      });

      const preview = toDeezerDeletePreview(job.result);
      if (!preview) {
        setNotice({
          kind: "error",
          text: "Impossible de lire l'etat de suppression Deezer.",
        });
        return;
      }

      setPending({ payload, preview });
      setNotice({
        kind: "info",
        text: "Etat suppression Deezer genere. Confirme ou annule.",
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
      const job = await runJob({
        action: "deezer_delete",
        payload: { ...payload, dry_run: false },
        actionLabel: "Suppression Deezer (execution)",
      });

      const result = toDeezerDeleteResult(job.result);
      if (!result) {
        setNotice({
          kind: "error",
          text: "Resultat suppression Deezer illisible.",
        });
        return;
      }

      if (result.deleted.length > 0) {
        const deletedIds = new Set(result.deleted.map((item) => item.id));
        setSelectedIds((current) =>
          current.filter((id) => !deletedIds.has(id)),
        );
      }

      if (result.failed.length > 0) {
        setNotice({
          kind: "error",
          text: `${result.deleted.length} playlists supprimees, ${result.failed.length} en echec.`,
        });
      } else {
        setNotice({
          kind: "info",
          text: `${result.deleted.length} playlists Deezer supprimees.`,
        });
      }
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Suppression Deezer</CardTitle>
        <CardDescription>
          Recherche, selection multiple, previsualisation puis confirmation de
          suppression.
        </CardDescription>
      </CardHeader>
      <CardContent>
        <form
          className="flex flex-col gap-5"
          onSubmit={(event) => void handlePreviewSubmit(event)}
        >
          <FieldGroup>
            <Field>
              <FieldLabel htmlFor="deezer-search">Recherche</FieldLabel>
              <Input
                id="deezer-search"
                value={query}
                onChange={(event) => setQuery(event.currentTarget.value)}
                placeholder="Titre ou ID"
                disabled={actionBusy}
              />
              <FieldDescription>
                {filteredPlaylists.length} playlists affichees,{" "}
                {selectedIds.length} selectionnees.
              </FieldDescription>
            </Field>
          </FieldGroup>

          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              type="button"
              onClick={selectAll}
              disabled={actionBusy}
            >
              Tout selectionner
            </Button>
            <Button
              variant="outline"
              type="button"
              onClick={clearSelection}
              disabled={actionBusy}
            >
              Vider selection
            </Button>
          </div>

          <Table containerClassName="max-h-72 overflow-y-auto rounded-lg border border-border">
            <TableHeader>
              <TableRow>
                <TableHead className="sticky top-0 z-10 w-12 bg-card">
                  Sel.
                </TableHead>
                <TableHead className="sticky top-0 z-10 bg-card">
                  Playlist
                </TableHead>
                <TableHead className="sticky top-0 z-10 bg-card">ID</TableHead>
                <TableHead className="sticky top-0 z-10 w-24 bg-card">
                  Tracks
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {filteredPlaylists.map((playlist) => (
                <TableRow key={playlist.id}>
                  <TableCell>
                    <Checkbox
                      checked={selectedSet.has(playlist.id)}
                      onCheckedChange={() => toggleSelection(playlist.id)}
                      disabled={actionBusy}
                    />
                  </TableCell>
                  <TableCell className="max-w-75 truncate">
                    {playlist.title}
                  </TableCell>
                  <TableCell className="max-w-[320px] truncate text-muted-foreground">
                    {playlist.id}
                  </TableCell>
                  <TableCell>{playlist.tracks}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>

          <Button
            type="submit"
            disabled={actionBusy || selectedIds.length === 0}
          >
            Lancer l'etat suppression
          </Button>
        </form>

        {pending ? (
          <div className="mt-4 flex flex-col gap-3 rounded-lg border border-border bg-muted/30 p-3">
            <p className="text-sm">
              Trouvees:{" "}
              <strong>{pending.preview.targets.length}</strong> | Introuvables:{" "}
              <strong>{pending.preview.missing_ids.length}</strong>
            </p>
            <div className="flex flex-wrap items-center gap-2">
              <Button
                variant="destructive"
                type="button"
                onClick={() => void handleConfirm()}
                disabled={actionBusy}
              >
                Confirmer suppression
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
