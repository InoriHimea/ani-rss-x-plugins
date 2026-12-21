//go:build wasip1

package anirssx

import (
	"encoding/json"
	"errors"
	"unsafe"
)

//go:wasmimport ani_host host_log
func wasmHostLog(levelPtr, levelLen, msgPtr, msgLen uint32)

//go:wasmimport ani_host host_http_fetch
func wasmHostHttpFetch(reqPtr, reqLen uint32) uint64

//go:wasmimport ani_host host_kv_get
func wasmHostKvGet(keyPtr, keyLen uint32) uint64

//go:wasmimport ani_host host_kv_set
func wasmHostKvSet(keyPtr, keyLen, valPtr uint32, valLen int32)

var (
	registeredHandler Handler
	allocTable        = make(map[uint32][]byte)
)

// Register registers the plugin entrypoint handler (call from init()).
func Register(h Handler) {
	registeredHandler = h
}

//go:wasmexport ani_abi_version
func aniAbiVersion() int32 {
	return ABIVersion
}

//go:wasmexport ani_alloc
func aniAlloc(length uint32) uint32 {
	if length == 0 {
		return 0
	}
	buf := make([]byte, length)
	ptr := uint32(uintptr(unsafe.Pointer(&buf[0])))
	allocTable[ptr] = buf
	return ptr
}

//go:wasmexport ani_free
func aniFree(ptr, length uint32) {
	if ptr == 0 {
		return
	}
	delete(allocTable, ptr)
}

//go:wasmexport ani_invoke
func aniInvoke(reqPtr, reqLen uint32) uint64 {
	var resp EnvelopeResponse
	if registeredHandler == nil {
		resp = Err("no plugin handler registered")
	} else if reqPtr == 0 || reqLen == 0 {
		resp = Err("empty request envelope")
	} else {
		raw := unsafe.Slice((*byte)(unsafe.Pointer(uintptr(reqPtr))), reqLen)
		var req EnvelopeRequest
		if err := json.Unmarshal(raw, &req); err != nil {
			resp = Err("invalid request json: " + err.Error())
		} else {
			resp = registeredHandler(req, wasmHost{})
		}
	}

	out, err := json.Marshal(resp)
	if err != nil {
		out = []byte(`{"ok":false,"data":null,"error":"encode response failed"}`)
	}
	outPtr := aniAlloc(uint32(len(out)))
	if outPtr != 0 && len(out) > 0 {
		copy(allocTable[outPtr], out)
	}
	return packPtrLen(outPtr, uint32(len(out)))
}

type wasmHost struct{}

func (wasmHost) Log(level, message string) {
	lp, ll := strPtrLen(level)
	mp, ml := strPtrLen(message)
	wasmHostLog(lp, ll, mp, ml)
}

func (wasmHost) HttpFetch(req HostHttpRequest) (HostHttpResponse, error) {
	raw, err := json.Marshal(req)
	if err != nil {
		return HostHttpResponse{}, err
	}
	rp, rl := bytesPtrLen(raw)
	packed := wasmHostHttpFetch(rp, rl)
	ptr, length := unpackPtrLen(packed)
	if ptr == 0 || length == 0 {
		return HostHttpResponse{}, errors.New("empty response from host_http_fetch")
	}
	defer aniFree(ptr, length)
	respBytes := unsafe.Slice((*byte)(unsafe.Pointer(uintptr(ptr))), length)
	var out HostHttpResponse
	if err := json.Unmarshal(respBytes, &out); err != nil {
		return HostHttpResponse{}, err
	}
	return out, nil
}

func (wasmHost) KvGet(key string) (string, bool) {
	kp, kl := strPtrLen(key)
	packed := wasmHostKvGet(kp, kl)
	if packed == 0 {
		return "", false
	}
	ptr, length := unpackPtrLen(packed)
	if ptr == 0 || length == 0 {
		return "", false
	}
	defer aniFree(ptr, length)
	valBytes := unsafe.Slice((*byte)(unsafe.Pointer(uintptr(ptr))), length)
	return string(valBytes), true
}

func (wasmHost) KvSet(key string, value *string) {
	kp, kl := strPtrLen(key)
	if value == nil {
		wasmHostKvSet(kp, kl, 0, -1)
		return
	}
	vp, vl := strPtrLen(*value)
	wasmHostKvSet(kp, kl, vp, int32(vl))
}

func packPtrLen(ptr, length uint32) uint64 {
	return (uint64(ptr) << 32) | uint64(length)
}

func unpackPtrLen(packed uint64) (uint32, uint32) {
	return uint32(packed >> 32), uint32(packed & 0xFFFFFFFF)
}

func strPtrLen(s string) (uint32, uint32) {
	if len(s) == 0 {
		return 0, 0
	}
	b := []byte(s)
	return uint32(uintptr(unsafe.Pointer(&b[0]))), uint32(len(b))
}

func bytesPtrLen(b []byte) (uint32, uint32) {
	if len(b) == 0 {
		return 0, 0
	}
	return uint32(uintptr(unsafe.Pointer(&b[0]))), uint32(len(b))
}
