import { useLocation } from "react-router-dom";
import { RefreshCcwIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { SidebarTrigger } from "@/components/ui/sidebar";
import { useAppContext } from "@/store/app-context";

function usePageTitle(): string {
  const location = useLocation();
  if (location.pathname === "/") {
    return "Dashboard";
  }
  if (location.pathname.startsWith("/operations")) {
    return "Operations";
  }
  if (location.pathname.startsWith("/jobs")) {
    return "Suivi des jobs";
  }
  if (location.pathname.startsWith("/settings")) {
    return "Reglages";
  }
  return "Mixentis";
}

export function AppHeader() {
  const pageTitle = usePageTitle();
  const { statusLine, refreshingData, actionBusy, refreshAllData } = useAppContext();

  return (
    <header className="sticky top-0 flex items-center justify-between gap-3 border-b border-border/70 bg-background/95 px-4 py-3 backdrop-blur md:px-6">
      <div className="flex min-w-0 items-center gap-3">
        <SidebarTrigger />
        <Separator orientation="vertical" className="h-5" />
        <div className="min-w-0">
          <h1 className="truncate text-lg font-semibold">{pageTitle}</h1>
          <p className="truncate text-xs text-muted-foreground">{statusLine}</p>
        </div>
      </div>

      <Button
        variant="outline"
        onClick={() => { void refreshAllData(); }}
        disabled={refreshingData || actionBusy}
      >
        <RefreshCcwIcon data-icon="inline-start" />
        {refreshingData ? "Actualisation..." : "Actualiser"}
      </Button>
    </header>
  );
}
