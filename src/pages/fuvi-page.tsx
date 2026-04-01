import { useState } from "react";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { BuildTab } from "@/features/fuvi/build-tab";
import { DownloadFuviTab } from "@/features/fuvi/download-tab";

type FuviTab = "build" | "download";

export function FuviPage() {
  const [tab, setTab] = useState<FuviTab>("build");

  function handleTabChange(value: string) {
    if (value === "build" || value === "download") {
      setTab(value as FuviTab);
    }
  }

  return (
    <div className="flex flex-1 flex-col gap-4 p-4 md:p-6">
      <Card>
        <CardHeader>
          <CardTitle>Fuvi Clan</CardTitle>
          <CardDescription>
            Transfert Deezer vers Fuvi et telechargement des playlists Fuvi.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <Tabs value={tab} onValueChange={handleTabChange} className="w-full">
            <TabsList className="grid h-auto w-full grid-cols-2 gap-1">
              <TabsTrigger value="build">Deezer vers Fuvi</TabsTrigger>
              <TabsTrigger value="download">Telechargement</TabsTrigger>
            </TabsList>

            <TabsContent value="build">
              <BuildTab />
            </TabsContent>

            <TabsContent value="download">
              <DownloadFuviTab />
            </TabsContent>
          </Tabs>
        </CardContent>
      </Card>
    </div>
  );
}
