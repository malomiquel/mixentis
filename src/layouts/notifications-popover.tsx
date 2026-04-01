import { useNavigate } from "react-router-dom";
import {
  BellIcon,
  CheckCircle2Icon,
  Clock3Icon,
  RefreshCcwIcon,
  TriangleAlertIcon,
  XCircleIcon,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { formatUnixDate, jobStatusVariant } from "@/utils/helpers";
import { useAppContext } from "@/store/app-context";

export function NotificationsPopover() {
  const navigate = useNavigate();
  const {
    notice,
    setNotice,
    sortedJobs,
    activeJobs,
    failedJobs,
    refreshingData,
    actionBusy,
    refreshAllData,
  } = useAppContext();

  const notifCount = activeJobs + failedJobs + (notice ? 1 : 0);

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        aria-label="Notifications et suivi jobs"
        className="relative inline-flex h-8 w-8 shrink-0 cursor-default items-center justify-center rounded-lg text-sidebar-foreground outline-none hover:bg-sidebar-accent hover:text-sidebar-accent-foreground focus-visible:ring-2 focus-visible:ring-sidebar-ring"
      >
        <BellIcon className="size-4" />
        {notifCount > 0 ? (
          <span className="absolute -top-0.5 -right-0.5 inline-flex min-h-3.5 min-w-3.5 items-center justify-center rounded-full bg-destructive px-1 text-[9px] font-semibold text-destructive-foreground leading-none">
            {notifCount > 99 ? "99+" : notifCount}
          </span>
        ) : null}
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" side="right" sideOffset={8} className="w-80">
        <DropdownMenuGroup>
          <DropdownMenuLabel>Notifications</DropdownMenuLabel>
          {notice ? (
            <DropdownMenuItem
              onClick={() => setNotice(null)}
              className="items-start"
            >
              <TriangleAlertIcon className="mt-0.5 shrink-0" />
              <span className="line-clamp-2 flex-1">{notice.text}</span>
              <XCircleIcon className="mt-0.5 shrink-0 text-muted-foreground" />
            </DropdownMenuItem>
          ) : (
            <DropdownMenuItem disabled>
              <CheckCircle2Icon />
              <span>Aucune notification.</span>
            </DropdownMenuItem>
          )}
        </DropdownMenuGroup>

        <DropdownMenuSeparator />

        <DropdownMenuGroup>
          <DropdownMenuLabel>Jobs recents</DropdownMenuLabel>
          {sortedJobs.slice(0, 6).map((job) => (
            <DropdownMenuItem
              key={job.id}
              onClick={() => navigate("/jobs")}
              className="flex items-start gap-2"
            >
              {job.status === "running" || job.status === "queued" ? (
                <Clock3Icon className="mt-0.5 shrink-0 text-blue-500" />
              ) : job.status === "error" ? (
                <XCircleIcon className="mt-0.5 shrink-0 text-destructive" />
              ) : (
                <CheckCircle2Icon className="mt-0.5 shrink-0 text-green-500" />
              )}
              <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                <span className="truncate text-sm font-medium">{job.action}</span>
                <span className="truncate text-xs text-muted-foreground">
                  {formatUnixDate(job.created_at)}
                </span>
              </div>
              <Badge variant={jobStatusVariant(job.status)} className="shrink-0 text-[10px]">
                {job.status}
              </Badge>
            </DropdownMenuItem>
          ))}
          {sortedJobs.length === 0 && (
            <DropdownMenuItem disabled>
              <span>Aucun job pour le moment.</span>
            </DropdownMenuItem>
          )}
        </DropdownMenuGroup>

        <DropdownMenuSeparator />

        <DropdownMenuGroup>
          <DropdownMenuItem onClick={() => navigate("/jobs")}>
            Voir tous les jobs
          </DropdownMenuItem>
          <DropdownMenuItem
            onClick={() => { void refreshAllData(); }}
            disabled={refreshingData || actionBusy}
          >
            <RefreshCcwIcon />
            <span>
              {refreshingData ? "Actualisation..." : "Actualiser toutes les donnees"}
            </span>
          </DropdownMenuItem>
        </DropdownMenuGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
