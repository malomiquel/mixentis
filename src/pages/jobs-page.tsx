import { RefreshCcwIcon } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { useAppContext } from "@/store/app-context";
import { formatUnixDate, jobStatusVariant } from "@/utils/helpers";
import { buildJobLines } from "@/services/music-manager";

export function JobsPage() {
  const { sortedJobs, refreshingData, runningAction, refreshJobs } =
    useAppContext();

  return (
    <div className="flex flex-1 flex-col gap-4 p-4 md:p-6">
      <Card>
        <CardHeader>
          <CardTitle>Suivi des jobs</CardTitle>
          <CardDescription>
            Execution en temps reel avec statut, logs recents et
            resultat/erreur.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              type="button"
              onClick={() => void refreshJobs()}
              disabled={refreshingData}
            >
              <RefreshCcwIcon data-icon="inline-start" />
              Rafraichir jobs
            </Button>
            <Badge variant={runningAction ? "default" : "secondary"}>
              {runningAction
                ? `Action en cours: ${runningAction}`
                : "Aucune action en cours"}
            </Badge>
          </div>

          {sortedJobs.length === 0 ? (
            <p className="mt-4 text-sm text-muted-foreground">
              Aucun job pour le moment.
            </p>
          ) : (
            <div className="mt-4 grid gap-3">
              {sortedJobs.map((job) => (
                <Card key={job.id}>
                  <CardHeader>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div>
                        <CardTitle className="text-base">
                          {job.action}
                        </CardTitle>
                        <CardDescription>
                          ID: {job.id} | Cree: {formatUnixDate(job.created_at)}
                        </CardDescription>
                      </div>
                      <Badge variant={jobStatusVariant(job.status)}>
                        {job.status}
                      </Badge>
                    </div>
                  </CardHeader>
                  <CardContent>
                    <pre className="max-h-64 overflow-auto rounded-md bg-muted p-3 font-mono text-xs leading-relaxed text-foreground">
                      {buildJobLines(job).join("\n")}
                    </pre>
                  </CardContent>
                </Card>
              ))}
            </div>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
