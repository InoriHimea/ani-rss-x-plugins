package main

import (
	"testing"

	"github.com/InoriHimea/ani-rss-x-plugins/sdk/go/anirssx"
)

type mockHost struct {
	body string
	urls []string
}

func (m *mockHost) Log(level, message string) {}
func (m *mockHost) HttpFetch(req anirssx.HostHttpRequest) (anirssx.HostHttpResponse, error) {
	m.urls = append(m.urls, req.URL)
	return anirssx.HostHttpResponse{Status: 200, Body: m.body}, nil
}
func (m *mockHost) KvGet(key string) (string, bool) { return "", false }
func (m *mockHost) KvSet(key string, value *string) {}

const sampleAcgnxXML = `<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0"><channel>
<title><![CDATA[動畫 - 末日動漫資源庫]]></title>
<item>
  <title><![CDATA[【喵萌奶茶屋】★01月新番★[葬送的芙莉蓮 / Sousou no Frieren][01][1080p][繁日雙語]]]></title>
  <link>https://share.acgnx.se/show-abc123.html</link>
  <description><![CDATA[<a href="https://share.acgnx.se/show-abc123.html">title</a> | 512.5MB | 動畫 | <a href="magnet:?xt=urn:btih:abc123">abc123</a>]]></description>
  <author><![CDATA[nekomoekissaten]]></author>
  <enclosure url="magnet:?xt=urn:btih:abc123" length="1" type="application/x-bittorrent" />
  <pubDate>Fri, 25 Dec 2026 01:01:00 +0800</pubDate>
</item>
<item>
  <title><![CDATA[[LoliHouse] 葬送的芙莉蓮 / Sousou no Frieren - 02 [WebRip 1080p]]]></title>
  <link>https://share.acgnx.se/show-def456.html</link>
  <description><![CDATA[desc | 1.2GB | 動畫]]></description>
  <author><![CDATA[LoliHouse]]></author>
  <enclosure url="magnet:?xt=urn:btih:def456" length="1" type="application/x-bittorrent" />
  <pubDate>Fri, 25 Dec 2026 02:00:00 +0800</pubDate>
</item>
</channel></rss>`

func TestCatalogAndGroups(t *testing.T) {
	h := &mockHost{body: sampleAcgnxXML}
	res := handle(anirssx.EnvelopeRequest{
		Method:  "rss_source.list_catalog",
		Config:  map[string]any{"baseUrl": "https://share.acgnx.se", "defaultSortId": "1"},
		Payload: map[string]any{"season": "1"},
	}, h)
	if !res.OK {
		t.Fatalf("catalog failed: %s", res.Error)
	}
	cat := res.Data.(anirssx.RssSourceCatalog)
	if cat.TotalItem != 1 {
		t.Fatalf("expected 1 deduplicated anime, got %d (%+v)", cat.TotalItem, cat)
	}
	if cat.Weeks[0].Items[0].Title != "葬送的芙莉蓮" {
		t.Fatalf("unexpected clean title: %q", cat.Weeks[0].Items[0].Title)
	}

	gRes := handle(anirssx.EnvelopeRequest{
		Method:  "rss_source.list_groups",
		Config:  map[string]any{"baseUrl": "https://share.acgnx.se", "defaultSortId": "1"},
		Payload: map[string]any{"id": cat.Weeks[0].Items[0].ID},
	}, h)
	if !gRes.OK {
		t.Fatalf("groups failed: %s", gRes.Error)
	}
	groups := gRes.Data.([]anirssx.RssSourceGroup)
	if len(groups) != 2 {
		t.Fatalf("expected 2 fansub groups, got %d: %+v", len(groups), groups)
	}
	if groups[0].Items[0].FormatSize == "" || groups[0].Items[0].Magnet == "" {
		t.Fatalf("missing size or magnet: %+v", groups[0].Items[0])
	}
}
