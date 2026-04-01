import { useNavigate } from "react-router-dom";
import {
  ListMusicIcon,
  Music2Icon,
  Music4Icon,
  Settings2Icon,
  WavesIcon,
} from "lucide-react";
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
import { useAppContext } from "@/store/app-context";
import { formatUnixDate, jobStatusVariant } from "@/utils/helpers";

export function DashboardPage() {
  const navigate = useNavigate();
  const {
    deezerPlaylists,
    fuviPlaylists,
    soundcloudPlaylists,
    soundcloudStatus,
    validCookies,
    activeJobs,
    failedJobs,
    statusLine,
    sortedJobs,
  } = useAppContext();

  const recentJobs = sortedJobs.slice(0, 5);

  return (
    <div className="flex flex-1 flex-col gap-4 p-4 md:p-6">
      <section className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <Card>
          <CardHeader>
            <CardDescription>Playlists Deezer</CardDescription>
            <CardTitle>{deezerPlaylists.length}</CardTitle>
          </CardHeader>
          <CardContent>
            <p className="text-sm text-muted-foreground">
              Catalogue source disponible.
            </p>
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardDescription>Playlists Fuvi</CardDescription>
            <CardTitle>{fuviPlaylists.length}</CardTitle>
          </CardHeader>
          <CardContent>
            <p className="text-sm text-muted-foreground">
              Bibliotheque cible synchronisee.
            </p>
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardDescription>Playlists SoundCloud</CardDescription>
            <CardTitle>
              {soundcloudStatus?.connected ? soundcloudPlaylists.length : "—"}
            </CardTitle>
          </CardHeader>
          <CardContent>
            <p className="text-sm text-muted-foreground">
              {soundcloudStatus?.connected
                ? `${soundcloudStatus.display_name ?? "connecte"}`
                : "Non connecte."}
            </p>
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardDescription>Jobs actifs / erreurs</CardDescription>
            <CardTitle>
              {activeJobs} / {failedJobs}
            </CardTitle>
          </CardHeader>
          <CardContent>
            <p className="text-sm text-muted-foreground">
              Suivi live dans le dropdown et la page Jobs.
            </p>
          </CardContent>
        </Card>
      </section>

      <section className="grid gap-4 lg:grid-cols-[1.1fr_1fr]">
        <Card>
          <CardHeader>
            <CardTitle>Vue d'ensemble</CardTitle>
            <CardDescription>{statusLine}</CardDescription>
          </CardHeader>
          <CardContent>
            <div className="flex flex-wrap gap-2">
              <Button onClick={() => navigate("/deezer")}>
                <WavesIcon data-icon="inline-start" />
                Deezer
              </Button>
              <Button variant="outline" onClick={() => navigate("/fuvi")}>
                <Music4Icon data-icon="inline-start" />
                Fuvi Clan
              </Button>
              <Button variant="outline" onClick={() => navigate("/soundcloud")}>
                <Music2Icon data-icon="inline-start" />
                SoundCloud
              </Button>
              <Button variant="outline" onClick={() => navigate("/settings")}>
                <Settings2Icon data-icon="inline-start" />
                Reglages
              </Button>
              <Button variant="outline" onClick={() => navigate("/jobs")}>
                <ListMusicIcon data-icon="inline-start" />
                Jobs
              </Button>
            </div>
          </CardContent>
          <CardFooter>
            <p className="text-sm text-muted-foreground">
              <Badge variant="secondary">{validCookies}/2</Badge>{" "}
              cookies valides
            </p>
          </CardFooter>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Derniers jobs</CardTitle>
            <CardDescription>
              {recentJobs.length === 0 ? "Aucun job" : "Dernieres executions"}
            </CardDescription>
          </CardHeader>
          <CardContent>
            {recentJobs.length === 0 ? (
              <p className="text-sm text-muted-foreground">
                Aucun job pour le moment.
              </p>
            ) : (
              <div className="flex flex-col gap-2">
                {recentJobs.map((job) => (
                  <div
                    key={job.id}
                    className="flex items-center justify-between rounded-lg border border-border bg-card px-3 py-2"
                  >
                    <div className="min-w-0">
                      <p className="truncate text-sm font-medium">
                        {job.action}
                      </p>
                      <p className="truncate text-xs text-muted-foreground">
                        {formatUnixDate(job.created_at)}
                      </p>
                    </div>
                    <Badge variant={jobStatusVariant(job.status)}>
                      {job.status}
                    </Badge>
                  </div>
                ))}
              </div>
            )}
          </CardContent>
        </Card>
      </section>
    </div>
  );
}
