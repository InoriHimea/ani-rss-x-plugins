//go:build !wasip1

package anirssx

var registeredHandler Handler

// Register registers the plugin entrypoint handler (host-side no-op for unit tests).
func Register(h Handler) {
	registeredHandler = h
}
