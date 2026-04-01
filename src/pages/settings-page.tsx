import { useState } from "react";
import { FolderOpenIcon, RefreshCwIcon, Trash2Icon, UnplugIcon } from "lucide-react";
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
import { useAppContext } from "@/store/app-context";
import { cookieBadgeLabel, cookieBadgeVariant, formatUnixDate } from "@/utils/helpers";
import type { CookieProvider } from "@/services/music-manager";

export function SettingsPage() {
  const {
    cookies,
    downloadsDirectory,
    deezerArlStatus,
    validCookies,
    activeJobs,
    failedJobs,
    actionBusy,
    savingArl,
    handleCookieUpload,
    handleChooseDownloadsDirectory,
    handleResetDownloadsDirectory,
    verifyProviderConnection,
    disconnectProviderConnection,
    handleSaveDeezerArl,
    handleDeleteDeezerArl,
  } = useAppContext();

  const [arlInput, setArlInput] = useState("");

  return (
    <div className="flex flex-1 flex-col gap-4 p-4 md:p-6">
      <section className="grid gap-4 xl:grid-cols-[1.1fr_1fr]">
        <Card>
          <CardHeader>
            <CardTitle>Dossier de telechargement</CardTitle>
            <CardDescription>
              Configure le dossier local utilise pour les telechargements Fuvi.
            </CardDescription>
          </CardHeader>
          <CardContent>
            <p className="text-sm">
              Dossier actuel:{" "}
              <strong>{downloadsDirectory?.path ?? "chargement..."}</strong>
              {downloadsDirectory?.is_default ? " (par defaut)" : ""}
            </p>
          </CardContent>
          <CardFooter className="flex flex-wrap items-center gap-2">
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
          </CardFooter>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Sante des integrations</CardTitle>
            <CardDescription>
              Controle rapide des sessions cookies et de la file de jobs.
            </CardDescription>
          </CardHeader>
          <CardContent>
            <div className="flex flex-col gap-2">
              <div className="flex items-center justify-between rounded-md border border-border p-3">
                <span className="text-sm">Cookies valides</span>
                <Badge variant={validCookies === 2 ? "default" : "secondary"}>
                  {validCookies}/2
                </Badge>
              </div>
              <div className="flex items-center justify-between rounded-md border border-border p-3">
                <span className="text-sm">Jobs actifs</span>
                <Badge variant={activeJobs > 0 ? "default" : "outline"}>
                  {activeJobs}
                </Badge>
              </div>
              <div className="flex items-center justify-between rounded-md border border-border p-3">
                <span className="text-sm">Jobs en erreur</span>
                <Badge variant={failedJobs > 0 ? "destructive" : "outline"}>
                  {failedJobs}
                </Badge>
              </div>
            </div>
          </CardContent>
        </Card>
      </section>

      <Card>
        <CardHeader>
          <CardTitle>Connexion Deezer par ARL</CardTitle>
          <CardDescription>
            L'ARL (Application Request Licence) est un token de session Deezer permettant de
            telecharger les titres complets. Recupere-le depuis ta session Deezer active.
          </CardDescription>
        </CardHeader>
        <CardContent className="flex flex-col gap-4">
          {deezerArlStatus?.valid ? (
            <div className="rounded-lg border border-green-500/30 bg-green-500/10 p-3 text-sm">
              <div className="flex items-center justify-between">
                <span className="font-medium text-green-700 dark:text-green-400">
                  Connecte: {deezerArlStatus.user_name}
                </span>
                <Badge variant={deezerArlStatus.is_free_account ? "secondary" : "default"}>
                  {deezerArlStatus.is_free_account ? "Free" : "Premium"}
                </Badge>
              </div>
            </div>
          ) : deezerArlStatus?.exists ? (
            <div className="rounded-lg border border-destructive/30 bg-destructive/10 p-3 text-sm text-destructive">
              ARL expire ou invalide: {deezerArlStatus.error ?? "erreur inconnue"}
            </div>
          ) : null}

          <FieldGroup>
            <Field>
              <FieldLabel htmlFor="deezer-arl-input">
                {deezerArlStatus?.valid ? "Mettre a jour l'ARL" : "Entrer l'ARL Deezer"}
              </FieldLabel>
              <Input
                id="deezer-arl-input"
                type="password"
                placeholder="Colle ton ARL Deezer ici (192 caracteres)"
                value={arlInput}
                onChange={(e) => setArlInput(e.target.value)}
                disabled={savingArl}
                className="font-mono text-xs"
              />
            </Field>
          </FieldGroup>
        </CardContent>
        <CardFooter className="flex flex-wrap gap-2">
          <Button
            type="button"
            onClick={() => {
              void handleSaveDeezerArl(arlInput).then(() => setArlInput(""));
            }}
            disabled={savingArl || !arlInput.trim()}
          >
            {savingArl ? "Validation..." : "Enregistrer l'ARL"}
          </Button>
          {deezerArlStatus?.exists ? (
            <Button
              variant="destructive"
              type="button"
              onClick={() => void handleDeleteDeezerArl()}
              disabled={savingArl}
            >
              <Trash2Icon data-icon="inline-start" />
              Supprimer l'ARL
            </Button>
          ) : null}
        </CardFooter>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Connexions Fuvi / SoundCloud</CardTitle>
          <CardDescription>
            Gere les connexions de chaque service (import, verification, deconnexion).
          </CardDescription>
        </CardHeader>
        <CardContent>
          <div className="grid gap-4 lg:grid-cols-2">
            {(["fuvi", "soundcloud"] as CookieProvider[]).map((provider) => {
              const cookie = cookies[provider];
              const providerLabel =
                provider === "soundcloud"
                  ? "SoundCloud"
                  : "Fuvi";
              return (
                <Card key={provider}>
                  <CardHeader>
                    <div className="flex items-center justify-between gap-2">
                      <CardTitle className="text-base">
                        {providerLabel}
                      </CardTitle>
                      <Badge variant={cookieBadgeVariant(cookie)}>
                        {cookieBadgeLabel(cookie)}
                      </Badge>
                    </div>
                    <CardDescription>{cookie.file_name}</CardDescription>
                  </CardHeader>
                  <CardContent>
                    <div className="flex flex-col gap-1 text-sm text-muted-foreground">
                      <p>Cookies: {cookie.cookie_count}</p>
                      <p>Mise a jour: {formatUnixDate(cookie.updated_at)}</p>
                      {cookie.error ? (
                        <p className="text-destructive">
                          Erreur JSON: {cookie.error}
                        </p>
                      ) : null}
                      {cookie.auth_error ? (
                        <p className="text-destructive">
                          Erreur session: {cookie.auth_error}
                        </p>
                      ) : null}
                    </div>
                  </CardContent>
                  <CardFooter>
                    <div className="flex w-full flex-col gap-3">
                      <FieldGroup className="w-full">
                        <Field>
                          <FieldLabel htmlFor={`cookie-${provider}`}>
                            Importer JSON
                          </FieldLabel>
                          <Input
                            id={`cookie-${provider}`}
                            type="file"
                            accept="application/json,.json"
                            onChange={(event) =>
                              void handleCookieUpload(provider, event)
                            }
                            disabled={actionBusy}
                          />
                        </Field>
                      </FieldGroup>
                      <div className="grid grid-cols-2 gap-2">
                        <Button
                          variant="outline"
                          type="button"
                          onClick={() => void verifyProviderConnection(provider)}
                          disabled={actionBusy}
                        >
                          <RefreshCwIcon data-icon="inline-start" />
                          Verifier
                        </Button>
                        <Button
                          variant="destructive"
                          type="button"
                          onClick={() => void disconnectProviderConnection(provider)}
                          disabled={actionBusy || !cookie.exists}
                        >
                          <UnplugIcon data-icon="inline-start" />
                          Deconnecter
                        </Button>
                      </div>
                    </div>
                  </CardFooter>
                </Card>
              );
            })}
          </div>
        </CardContent>
      </Card>
    </div>
  );
}
