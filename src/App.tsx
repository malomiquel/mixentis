import { HashRouter, Navigate, Route, Routes } from "react-router-dom";
import { TriangleAlertIcon } from "lucide-react";
import {
  Alert,
  AlertAction,
  AlertDescription,
  AlertTitle,
} from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar";
import { TooltipProvider } from "@/components/ui/tooltip";
import { AppProvider, useAppContext } from "@/store/app-context";
import { AppHeader } from "@/layouts/app-header";
import { AppSidebar } from "@/layouts/app-sidebar";
import { DashboardPage } from "@/pages/dashboard-page";
import { DeezerPage } from "@/pages/deezer-page";
import { FuviPage } from "@/pages/fuvi-page";
import { SoundcloudPage } from "@/pages/soundcloud-page";
import { JobsPage } from "@/pages/jobs-page";
import { SettingsPage } from "@/pages/settings-page";

function NoticeAlert() {
  const { notice, setNotice } = useAppContext();

  if (!notice) {
    return null;
  }

  return (
    <div className="px-4 pt-4 md:px-6">
      <Alert variant={notice.kind === "error" ? "destructive" : "default"}>
        <TriangleAlertIcon />
        <AlertTitle>
          {notice.kind === "error" ? "Erreur" : "Information"}
        </AlertTitle>
        <AlertDescription>{notice.text}</AlertDescription>
        <AlertAction>
          <Button size="xs" variant="outline" onClick={() => setNotice(null)}>
            Fermer
          </Button>
        </AlertAction>
      </Alert>
    </div>
  );
}

function AppShell() {
  return (
    <SidebarProvider>
      <AppSidebar />
      <SidebarInset>
        <AppHeader />
        <NoticeAlert />
        <Routes>
          <Route path="/" element={<DashboardPage />} />
          <Route path="/deezer" element={<DeezerPage />} />
          <Route path="/fuvi" element={<FuviPage />} />
          <Route path="/soundcloud" element={<SoundcloudPage />} />
          <Route path="/jobs" element={<JobsPage />} />
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </SidebarInset>
    </SidebarProvider>
  );
}

function App() {
  return (
    <HashRouter>
      <TooltipProvider delay={100}>
        <AppProvider>
          <AppShell />
        </AppProvider>
      </TooltipProvider>
    </HashRouter>
  );
}

export default App;
