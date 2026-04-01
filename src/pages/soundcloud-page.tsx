import { useState } from "react";
import { RefreshCwIcon, UnplugIcon } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { DownloadSoundcloudTab } from "@/features/soundcloud/download-tab";
import { useAppContext } from "@/store/app-context";
import {
  cookieBadgeLabel,
  cookieBadgeVariant,
  formatUnixDate,
  toErrorMessage,
} from "@/utils/helpers";

type SoundcloudTab = "connection" | "download";

export function SoundcloudPage() {
  const {
    soundcloudPlaylists,
    soundcloudStatus,
    cookies,
    actionBusy,
    setNotice,
    handleCookieUpload,
    handleSoundcloudDisconnect,
    refreshSoundcloud,
  } = useAppContext();

  const [tab, setTab] = useState<SoundcloudTab>("connection");
  const soundcloudCookie = cookies.soundcloud;
  const isConnected = soundcloudStatus?.connected === true;

  function handleTabChange(value: string) {
    if (value === "connection" || value === "download") {
      setTab(value as SoundcloudTab);
    }
  }

  async function handleRefresh() {
    try {
      await refreshSoundcloud();
      setNotice({ kind: "info", text: "SoundCloud actualise." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleDisconnect() {
    await handleSoundcloudDisconnect();
  }

  return (
    <div className="flex flex-1 flex-col gap-4 p-4 md:p-6">
      <Card>
        <CardHeader>
          <CardTitle>SoundCloud</CardTitle>
          <CardDescription>
            Connexion SoundCloud, visualisation des playlists et telechargement local.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <Tabs value={tab} onValueChange={handleTabChange} className="w-full">
            <TabsList className="grid h-auto w-full grid-cols-2 gap-1">
              <TabsTrigger value="connection">Connexion</TabsTrigger>
              <TabsTrigger value="download">Telechargement</TabsTrigger>
            </TabsList>

            <TabsContent value="connection">
              <section className="grid gap-4 xl:grid-cols-[1fr_1.4fr]">
                <Card>
                  <CardHeader>
                    <div className="flex items-center justify-between gap-2">
                      <CardTitle>Connexion SoundCloud</CardTitle>
                      <Badge variant={isConnected ? "default" : "secondary"}>
                        {isConnected ? "connecte" : "deconnecte"}
                      </Badge>
                    </div>
                    <CardDescription>
                      {isConnected
                        ? `Connecte en tant que ${soundcloudStatus?.display_name ?? "utilisateur inconnu"}`
                        : "Importe un fichier JSON de cookies SoundCloud pour te connecter."}
                    </CardDescription>
                  </CardHeader>
                  <CardContent className="flex flex-col gap-4">
                    <div className="flex items-center justify-between rounded-md border border-border p-3 text-sm">
                      <span>Etat des cookies SoundCloud</span>
                      <Badge variant={cookieBadgeVariant(soundcloudCookie)}>
                        {cookieBadgeLabel(soundcloudCookie)}
                      </Badge>
                    </div>

                    <div className="grid gap-1 text-sm text-muted-foreground">
                      <p>Fichier: {soundcloudCookie.file_name}</p>
                      <p>Cookies: {soundcloudCookie.cookie_count}</p>
                      <p>Mise a jour: {formatUnixDate(soundcloudCookie.updated_at)}</p>
                      {soundcloudCookie.error ? (
                        <p className="text-destructive">Erreur JSON: {soundcloudCookie.error}</p>
                      ) : null}
                      {soundcloudCookie.auth_error ? (
                        <p className="text-destructive">Erreur session: {soundcloudCookie.auth_error}</p>
                      ) : null}
                    </div>

                    <FieldGroup>
                      <Field>
                        <FieldLabel htmlFor="soundcloud-cookie-input">Importer JSON</FieldLabel>
                        <Input
                          id="soundcloud-cookie-input"
                          type="file"
                          accept="application/json,.json"
                          onChange={(event) => void handleCookieUpload("soundcloud", event)}
                          disabled={actionBusy}
                        />
                        <p className="text-xs text-muted-foreground">
                          Requis: cookie <span className="font-mono">oauth_token</span>{" "}
                          depuis <span className="font-mono">soundcloud.com</span>.
                        </p>
                      </Field>
                    </FieldGroup>
                  </CardContent>
                  <CardFooter className="flex flex-wrap gap-2">
                    <Button
                      variant="outline"
                      type="button"
                      onClick={() => void handleRefresh()}
                      disabled={actionBusy}
                    >
                      <RefreshCwIcon data-icon="inline-start" />
                      Actualiser
                    </Button>
                    <Button
                      variant="destructive"
                      type="button"
                      onClick={() => void handleDisconnect()}
                      disabled={actionBusy || !soundcloudCookie.exists}
                    >
                      <UnplugIcon data-icon="inline-start" />
                      Deconnecter
                    </Button>
                  </CardFooter>
                </Card>

                <Card>
                  <CardHeader>
                    <CardTitle>Playlists SoundCloud</CardTitle>
                    <CardDescription>
                      {isConnected
                        ? `${soundcloudPlaylists.length} playlists trouvees`
                        : "Importe des cookies valides pour voir tes playlists."}
                    </CardDescription>
                  </CardHeader>
                  <CardContent>
                    {!isConnected ? (
                      <p className="text-sm text-muted-foreground">
                        La liste des playlists s'affichera apres verification des cookies.
                      </p>
                    ) : soundcloudPlaylists.length === 0 ? (
                      <p className="text-sm text-muted-foreground">
                        Aucune playlist trouvee sur ce compte SoundCloud.
                      </p>
                    ) : (
                      <div className="max-h-96 overflow-y-auto rounded-lg border border-border">
                        <ul className="flex flex-col">
                          {soundcloudPlaylists.map((playlist, index) => (
                            <li
                              key={playlist.id}
                              className={`flex items-center justify-between px-3 py-2 text-sm ${
                                index % 2 === 0 ? "bg-muted/30" : ""
                              }`}
                            >
                              <span className="min-w-0 flex-1 truncate">{playlist.title}</span>
                              <Badge variant="outline" className="ml-2 shrink-0">
                                {playlist.tracks}
                              </Badge>
                            </li>
                          ))}
                        </ul>
                      </div>
                    )}
                  </CardContent>
                </Card>
              </section>
            </TabsContent>

            <TabsContent value="download">
              <DownloadSoundcloudTab />
            </TabsContent>
          </Tabs>
        </CardContent>
      </Card>
    </div>
  );
}
