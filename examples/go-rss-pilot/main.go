package main

import (
	"fmt"
	"github.com/InoriHimea/ani-rss-x-plugins/sdk/go/anirssx"
)

func init() {
	anirssx.Register(handle)
}

func handle(req anirssx.EnvelopeRequest, host anirssx.HostClient) anirssx.EnvelopeResponse {
	host.Log("INFO", "go-rss-pilot invoked: "+req.Method)
	v := "go-wasip1-ok"
	host.KvSet("runtime_lang", &v)

	switch req.Method {
	case "rss_source.list_catalog":
		return anirssx.OK(anirssx.RssSourceCatalog{
			Seasons: []anirssx.RssSourceSeason{},
			Weeks: []anirssx.RssSourceWeek{
				{
					WeekLabel: "星期六",
					Items: []anirssx.RssSourceAnimeItem{
						{
							ID:    "go-anime-1",
							Title: "Go WASM Pilot Anime",
							URL:   "https://example.org/anime/go-anime-1",
						},
					},
				},
			},
			TotalItem: 1,
		})
	case "rss_source.list_groups":
		id := anirssx.DecodePayloadString(req.Payload, "id")
		if id == "" {
			return anirssx.Err("missing payload.id")
		}
		return anirssx.OK([]anirssx.RssSourceGroup{
			{
				ID:       "go-g1",
				Name:     "GoWasmFansub",
				RSS:      fmt.Sprintf("https://example.org/rss/%s.xml", id),
				AnimeKey: id,
				Items: []anirssx.RssSourceItem{
					{
						Title:      "[GoWasmFansub] Pilot - 01 [1080P]",
						FormatSize: "480 MB",
					},
				},
			},
		})
	default:
		return anirssx.Err("unsupported method: " + req.Method)
	}
}

func main() {}
