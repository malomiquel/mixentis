import { useState } from "react";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { SplitTab } from "@/features/deezer/split-tab";
import { DownloadDeezerTab } from "@/features/deezer/download-tab";
import { DeleteTab } from "@/features/deezer/delete-tab";

type DeezerTab = "split" | "download" | "delete";

export function DeezerPage() {
  const [tab, setTab] = useState<DeezerTab>("split");

  function handleTabChange(value: string) {
    if (value === "split" || value === "download" || value === "delete") {
      setTab(value as DeezerTab);
    }
  }

  return (
    <div className="flex flex-1 flex-col gap-4 p-4 md:p-6">
      <Card>
        <CardHeader>
          <CardTitle>Deezer</CardTitle>
          <CardDescription>
            Gestion des playlists Deezer: split par annee, telechargement et suppression.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <Tabs value={tab} onValueChange={handleTabChange} className="w-full">
            <TabsList className="grid h-auto w-full grid-cols-3 gap-1">
              <TabsTrigger value="split">Split</TabsTrigger>
              <TabsTrigger value="download">Telechargement</TabsTrigger>
              <TabsTrigger value="delete">Suppression</TabsTrigger>
            </TabsList>

            <TabsContent value="split">
              <SplitTab />
            </TabsContent>

            <TabsContent value="download">
              <DownloadDeezerTab />
            </TabsContent>

            <TabsContent value="delete">
              <DeleteTab />
            </TabsContent>
          </Tabs>
        </CardContent>
      </Card>
    </div>
  );
}
