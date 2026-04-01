import { useEffect, useState } from "react";
import { FolderOpenIcon } from "lucide-react";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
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

export function DownloadSoundcloudTab() {
  const {
    soundcloudPlaylists,
    downloadsDirectory,
    actionBusy,
    runJob,
    setNotice,
    handleChooseDownloadsDirectory,
    handleResetDownloadsDirectory,
  } = useAppContext();

  const [playlistId, setPlaylistId] = useState("");

  useEffect(() => {
    setPlaylistId((current) => {
      const hasCurrent = soundcloudPlaylists.some((item) => item.id === current);
      return hasCurrent ? current : "";
    });
  }, [soundcloudPlaylists]);

  const selectedPlaylist = soundcloudPlaylists.find((p) => p.id === playlistId);

  async function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();

    if (!playlistId) {
      setNotice({ kind: "error", text: "Selectionne une playlist SoundCloud." });
      return;
    }

    try {
      await runJob({
        action: "soundcloud_download",
        payload: { playlist_id: playlistId, dry_run: false },
        actionLabel: "Telechargement SoundCloud",
      });
      setNotice({ kind: "info", text: "Telechargement SoundCloud termine." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Telechargement SoundCloud</CardTitle>
        <CardDescription>
          Telecharge les titres d'une playlist SoundCloud (y compris Mes Likes).
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        <div className="rounded-lg border border-border bg-muted/30 p-3">
          <p className="text-sm">
            Dossier actuel:{" "}
            <strong>{downloadsDirectory?.path ?? "chargement..."}</strong>
            {downloadsDirectory?.is_default ? " (par defaut)" : ""}
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            <Button
              variant="outline"
              type="button"
              onClick={() => void handleChooseDownloadsDirectory()}
              disabled={actionBusy}
            >
              <FolderOpenIcon data-icon="inline-start" />
              Choisir un dossier
            </Button>
            <Button
              variant="outline"
              type="button"
              onClick={() => void handleResetDownloadsDirectory()}
              disabled={actionBusy || downloadsDirectory?.is_default === true}
            >
              Revenir au dossier par defaut
            </Button>
          </div>
        </div>

        <form
          className="flex flex-col gap-5"
          onSubmit={(event) => void handleSubmit(event)}
        >
          <FieldGroup>
            <Field>
              <FieldLabel>Playlist SoundCloud</FieldLabel>
              <Select
                value={playlistId || null}
                onValueChange={(value) => setPlaylistId(String(value ?? ""))}
                disabled={actionBusy}
              >
                <SelectTrigger className="w-full">
                  <SelectValue placeholder="Selectionner une playlist SoundCloud">
                    {selectedPlaylist
                      ? `${selectedPlaylist.title} (${selectedPlaylist.tracks})`
                      : null}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    {soundcloudPlaylists.map((playlist) => (
                      <SelectItem key={playlist.id} value={playlist.id}>
                        {playlist.title} ({playlist.tracks})
                      </SelectItem>
                    ))}
                  </SelectGroup>
                </SelectContent>
              </Select>
            </Field>
          </FieldGroup>

          <Button type="submit" disabled={actionBusy || !playlistId}>
            Telecharger
          </Button>
        </form>
      </CardContent>
    </Card>
  );
}
