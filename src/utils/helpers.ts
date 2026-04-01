import type { CookieStatus, JobStatus } from "@/services/music-manager";
import type { LucideIcon } from "lucide-react";
import {
  LayoutDashboardIcon,
  ListMusicIcon,
  Music2Icon,
  Music4Icon,
  Settings2Icon,
  WavesIcon,
} from "lucide-react";
import type { CookiesStatus } from "@/services/music-manager";

export type NavigationItem = {
  href: string;
  label: string;
  icon: LucideIcon;
};

export const navigationItems: NavigationItem[] = [
  { href: "/", label: "Dashboard", icon: LayoutDashboardIcon },
  { href: "/deezer", label: "Deezer", icon: WavesIcon },
  { href: "/fuvi", label: "Fuvi Clan", icon: Music4Icon },
  { href: "/soundcloud", label: "SoundCloud", icon: Music2Icon },
  { href: "/jobs", label: "Jobs", icon: ListMusicIcon },
  { href: "/settings", label: "Reglages", icon: Settings2Icon },
];

export const emptyCookiesStatus: CookiesStatus = {
  fuvi: {
    provider: "fuvi",
    file_name: "music.fuvi-clan.com_cookies.json",
    exists: false,
    valid_json: false,
    cookie_count: 0,
    size_bytes: 0,
    updated_at: null,
    error: null,
    auth_valid: null,
    auth_error: null,
    ready: false,
  },
  soundcloud: {
    provider: "soundcloud",
    file_name: "soundcloud.com_cookies.json",
    exists: false,
    valid_json: false,
    cookie_count: 0,
    size_bytes: 0,
    updated_at: null,
    error: null,
    auth_valid: null,
    auth_error: null,
    ready: false,
  },
};

export function toErrorMessage(error: unknown): string {
  if (error instanceof Error && error.message.trim()) {
    return error.message;
  }
  if (typeof error === "string" && error.trim()) {
    return error;
  }
  return "Erreur inconnue";
}

export function formatUnixDate(value?: number | null): string {
  if (!value) {
    return "-";
  }
  return new Date(value * 1000).toLocaleString("fr-FR");
}

export function cookieBadgeLabel(cookie: CookieStatus): string {
  if (!cookie.exists) {
    return "absent";
  }
  if (!cookie.valid_json) {
    return "json invalide";
  }
  if (cookie.auth_valid === false) {
    return "session invalide";
  }
  if (cookie.ready) {
    return "valide";
  }
  return "verification";
}

export function cookieBadgeVariant(
  cookie: CookieStatus,
): "default" | "destructive" | "secondary" {
  if (cookie.ready) {
    return "default";
  }
  if (!cookie.exists || !cookie.valid_json || cookie.auth_valid === false) {
    return "destructive";
  }
  return "secondary";
}

export function jobStatusVariant(
  status: JobStatus,
): "default" | "secondary" | "outline" | "destructive" {
  if (status === "running") {
    return "default";
  }
  if (status === "queued") {
    return "secondary";
  }
  if (status === "error") {
    return "destructive";
  }
  return "outline";
}
