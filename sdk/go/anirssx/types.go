package anirssx

import "encoding/json"

const ABIVersion int32 = 1

type EnvelopeRequest struct {
	ABI       int32                  `json:"abi"`
	RequestID string                 `json:"requestId"`
	Method    string                 `json:"method"`
	Config    map[string]any         `json:"config"`
	Payload   map[string]any         `json:"payload"`
}

type EnvelopeResponse struct {
	OK    bool   `json:"ok"`
	Data  any    `json:"data"`
	Error string `json:"error,omitempty"`
}

func OK(data any) EnvelopeResponse {
	return EnvelopeResponse{OK: true, Data: data}
}

func Err(msg string) EnvelopeResponse {
	return EnvelopeResponse{OK: false, Error: msg}
}

type HostHttpRequest struct {
	Method    string            `json:"method"`
	URL       string            `json:"url"`
	Headers   map[string]string `json:"headers,omitempty"`
	Body      string            `json:"body,omitempty"`
	TimeoutMs int               `json:"timeoutMs,omitempty"`
}

type HostHttpResponse struct {
	Status  int               `json:"status"`
	Headers map[string]string `json:"headers,omitempty"`
	Body    string            `json:"body"`
}

type RssSourceCatalog struct {
	Seasons   []RssSourceSeason `json:"seasons"`
	Weeks     []RssSourceWeek   `json:"weeks"`
	TotalItem int               `json:"totalItem"`
}

type RssSourceSeason struct {
	Value    string `json:"value"`
	Label    string `json:"label"`
	Year     *int   `json:"year,omitempty"`
	Season   string `json:"season,omitempty"`
	Selected *bool  `json:"selected,omitempty"`
}

type RssSourceWeek struct {
	WeekLabel string               `json:"weekLabel"`
	Items     []RssSourceAnimeItem `json:"items"`
}

type RssSourceAnimeItem struct {
	ID     string   `json:"id"`
	BgmID  string   `json:"bgmId,omitempty"`
	BgmURL string   `json:"bgmUrl,omitempty"`
	URL    string   `json:"url,omitempty"`
	Title  string   `json:"title"`
	Cover  string   `json:"cover,omitempty"`
	Score  *float64 `json:"score,omitempty"`
	Exists *bool    `json:"exists,omitempty"`
}

type RssSourceGroup struct {
	ID        string          `json:"id"`
	Name      string          `json:"name"`
	RSS       string          `json:"rss"`
	BgmID     string          `json:"bgmId,omitempty"`
	BgmURL    string          `json:"bgmUrl,omitempty"`
	AnimeKey  string          `json:"animeKey,omitempty"`
	UpdateDay string          `json:"updateDay,omitempty"`
	Items     []RssSourceItem `json:"items"`
}

type RssSourceItem struct {
	Title      string `json:"title"`
	Magnet     string `json:"magnet,omitempty"`
	Torrent    string `json:"torrent,omitempty"`
	Size       *int64 `json:"size,omitempty"`
	FormatSize string `json:"formatSize,omitempty"`
}

type HostClient interface {
	Log(level, message string)
	HttpFetch(req HostHttpRequest) (HostHttpResponse, error)
	KvGet(key string) (string, bool)
	KvSet(key string, value *string)
}

type Handler func(req EnvelopeRequest, host HostClient) EnvelopeResponse

func DecodePayloadString(payload map[string]any, key string) string {
	if payload == nil {
		return ""
	}
	v, ok := payload[key]
	if !ok || v == nil {
		return ""
	}
	if s, ok := v.(string); ok {
		return s
	}
	raw, err := json.Marshal(v)
	if err != nil {
		return ""
	}
	return string(raw)
}
