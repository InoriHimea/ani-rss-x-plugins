const std = @import("std");
const sdk = @import("anirssx");

export fn ani_abi_version() i32 {
    return sdk.ABI_VERSION;
}

export fn ani_alloc(len: usize) usize {
    return sdk.allocBytes(len);
}

export fn ani_free(ptr: usize, len: usize) void {
    sdk.freeBytes(ptr, len);
}

export fn ani_invoke(req_ptr: usize, req_len: usize) u64 {
    if (req_ptr == 0 or req_len == 0) {
        return sdk.returnSlice("{\"ok\":false,\"data\":null,\"error\":\"empty request\"}");
    }
    const req_bytes = @as([*]const u8, @ptrFromInt(req_ptr))[0..req_len];

    var arena = std.heap.ArenaAllocator.init(sdk.allocator);
    defer arena.deinit();
    const alloc = arena.allocator();

    const parsed = std.json.parseFromSlice(std.json.Value, alloc, req_bytes, .{}) catch {
        return sdk.returnSlice("{\"ok\":false,\"data\":null,\"error\":\"invalid request json\"}");
    };
    const root = parsed.value;
    if (root != .object) {
        return sdk.returnSlice("{\"ok\":false,\"data\":null,\"error\":\"request must be object\"}");
    }
    const method_val = root.object.get("method") orelse {
        return sdk.returnSlice("{\"ok\":false,\"data\":null,\"error\":\"missing method\"}");
    };
    if (method_val != .string) {
        return sdk.returnSlice("{\"ok\":false,\"data\":null,\"error\":\"method must be string\"}");
    }
    const method = method_val.string;

    sdk.log("INFO", method);
    sdk.kvSet("runtime_lang", "zig-freestanding-ok");

    if (std.mem.eql(u8, method, "rss_source.list_catalog")) {
        return sdk.returnSlice(
            "{\"ok\":true,\"data\":{\"seasons\":[],\"weeks\":[{\"weekLabel\":\"星期日\",\"items\":[{\"id\":\"zig-anime-1\",\"title\":\"Zig WASM Pilot Anime\",\"url\":\"https://example.org/anime/zig-anime-1\"}]}],\"totalItem\":1},\"error\":null}",
        );
    }

    if (std.mem.eql(u8, method, "rss_source.list_groups")) {
        var subject_id: []const u8 = "unknown";
        if (root.object.get("payload")) |payload_val| {
            if (payload_val == .object) {
                if (payload_val.object.get("id")) |id_val| {
                    if (id_val == .string and id_val.string.len > 0) {
                        subject_id = id_val.string;
                    }
                }
            }
        }
        const resp = std.fmt.allocPrint(
            alloc,
            "{{\"ok\":true,\"data\":[{{\"id\":\"zig-g1\",\"name\":\"ZigWasmFansub\",\"rss\":\"https://example.org/rss/{s}.xml\",\"animeKey\":\"{s}\",\"items\":[{{\"title\":\"[ZigWasmFansub] Pilot - 01 [1080P]\",\"formatSize\":\"420 MB\"}}]}}],\"error\":null}}",
            .{ subject_id, subject_id },
        ) catch {
            return sdk.returnSlice("{\"ok\":false,\"data\":null,\"error\":\"oom\"}");
        };
        return sdk.returnSlice(resp);
    }

    return sdk.returnSlice("{\"ok\":false,\"data\":null,\"error\":\"unsupported method\"}");
}
