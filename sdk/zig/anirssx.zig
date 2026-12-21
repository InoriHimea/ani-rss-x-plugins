const std = @import("std");

pub const ABI_VERSION: i32 = 1;

pub const allocator = std.heap.wasm_allocator;

extern "ani_host" fn host_log(level_ptr: usize, level_len: usize, msg_ptr: usize, msg_len: usize) void;
extern "ani_host" fn host_http_fetch(req_ptr: usize, req_len: usize) u64;
extern "ani_host" fn host_kv_get(key_ptr: usize, key_len: usize) u64;
extern "ani_host" fn host_kv_set(key_ptr: usize, key_len: usize, val_ptr: usize, val_len: isize) void;

pub fn log(level: []const u8, message: []const u8) void {
    host_log(@intFromPtr(level.ptr), level.len, @intFromPtr(message.ptr), message.len);
}

pub fn kvSet(key: []const u8, value: ?[]const u8) void {
    if (value) |v| {
        host_kv_set(@intFromPtr(key.ptr), key.len, @intFromPtr(v.ptr), @intCast(v.len));
    } else {
        host_kv_set(@intFromPtr(key.ptr), key.len, 0, -1);
    }
}

pub fn kvGet(key: []const u8) ?[]u8 {
    const packed_val = host_kv_get(@intFromPtr(key.ptr), key.len);
    if (packed_val == 0) return null;
    const ptr: usize = @intCast(packed_val >> 32);
    const len: usize = @intCast(packed_val & 0xFFFF_FFFF);
    if (ptr == 0 or len == 0) return null;
    return @as([*]u8, @ptrFromInt(ptr))[0..len];
}

pub fn httpFetchRaw(req_json: []const u8) ?[]u8 {
    const packed_val = host_http_fetch(@intFromPtr(req_json.ptr), req_json.len);
    if (packed_val == 0) return null;
    const ptr: usize = @intCast(packed_val >> 32);
    const len: usize = @intCast(packed_val & 0xFFFF_FFFF);
    if (ptr == 0 or len == 0) return null;
    return @as([*]u8, @ptrFromInt(ptr))[0..len];
}

pub fn packPtrLen(ptr: usize, len: usize) u64 {
    return (@as(u64, @intCast(ptr)) << 32) | @as(u64, @intCast(len));
}

pub fn allocBytes(len: usize) usize {
    if (len == 0) return 0;
    const slice = allocator.alloc(u8, len) catch return 0;
    return @intFromPtr(slice.ptr);
}

pub fn freeBytes(ptr: usize, len: usize) void {
    if (ptr == 0 or len == 0) return;
    const slice = @as([*]u8, @ptrFromInt(ptr))[0..len];
    allocator.free(slice);
}

pub fn returnSlice(bytes: []const u8) u64 {
    const ptr = allocBytes(bytes.len);
    if (ptr == 0) return 0;
    const dst = @as([*]u8, @ptrFromInt(ptr))[0..bytes.len];
    @memcpy(dst, bytes);
    return packPtrLen(ptr, bytes.len);
}
