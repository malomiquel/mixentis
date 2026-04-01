import { NavLink, useLocation } from "react-router-dom";
import { Music4Icon } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
} from "@/components/ui/sidebar";
import { navigationItems } from "@/utils/helpers";
import { useAppContext } from "@/store/app-context";
import { NotificationsPopover } from "@/layouts/notifications-popover";

export function AppSidebar() {
  const location = useLocation();
  const { activeJobs, failedJobs } = useAppContext();

  return (
    <Sidebar collapsible="icon" variant="inset">
      <SidebarHeader>
        <div className="flex items-center gap-2 px-2 py-1">
          <Music4Icon className="shrink-0" />
          <div className="flex min-w-0 flex-1 flex-col">
            <span className="truncate text-sm font-semibold">Mixentis</span>
            <span className="truncate text-xs text-sidebar-foreground/70">
              Deezer {"<>"} Fuvi control center
            </span>
          </div>
          <NotificationsPopover />
        </div>
      </SidebarHeader>

      <SidebarContent>
        <SidebarGroup>
          <SidebarGroupLabel>Navigation</SidebarGroupLabel>
          <SidebarGroupContent>
            <SidebarMenu>
              {navigationItems.map((item) => {
                const isActive =
                  item.href === "/"
                    ? location.pathname === "/"
                    : location.pathname.startsWith(item.href);

                return (
                  <SidebarMenuItem key={item.href}>
                    <SidebarMenuButton
                      render={
                        <NavLink to={item.href} end={item.href === "/"} />
                      }
                      isActive={isActive}
                      tooltip={item.label}
                    >
                      <item.icon />
                      <span>{item.label}</span>
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                );
              })}
            </SidebarMenu>
          </SidebarGroupContent>
        </SidebarGroup>
      </SidebarContent>

      <SidebarFooter>
        <div className="flex flex-col gap-2 rounded-lg border border-sidebar-border bg-sidebar-accent/30 p-2">
          <div className="flex items-center justify-between text-xs">
            <span className="text-sidebar-foreground/70">Jobs actifs</span>
            <Badge variant={activeJobs > 0 ? "default" : "outline"}>
              {activeJobs}
            </Badge>
          </div>
          <div className="flex items-center justify-between text-xs">
            <span className="text-sidebar-foreground/70">Erreurs</span>
            <Badge variant={failedJobs > 0 ? "destructive" : "outline"}>
              {failedJobs}
            </Badge>
          </div>
        </div>
      </SidebarFooter>

      <SidebarRail />
    </Sidebar>
  );
}
