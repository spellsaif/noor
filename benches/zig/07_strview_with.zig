const std = @import("std");

const RouteStat = struct {
    hits: i64,
    bytes: i64,
};

pub fn main(init: std.process.Init) !void {
    const alloc = std.heap.smp_allocator;
    const routes = [_][]const u8{
        "GET /api/v1/users/profile HTTP/1.1 — zero_copy_request_line_buffer",
        "GET /api/v1/orders/recent HTTP/1.1 — zero_copy_request_line_buffer",
        "GET /api/v1/health/status HTTP/1.1 — zero_copy_request_line_buffer",
        "GET /api/v1/metrics/query HTTP/1.1 — zero_copy_request_line_buffer",
    };

    var counts = std.AutoHashMap(i64, RouteStat).init(alloc);
    defer counts.deinit();
    var k: i64 = 0;
    while (k < 4) : (k += 1) {
        try counts.put(k, .{ .hits = 0, .bytes = 0 });
    }

    var i: i64 = 0;
    while (i < 10_000_000) : (i += 1) {
        const idx = @rem(i, 4);
        const path = routes[@intCast(idx)][4..25];
        const st = counts.getPtr(idx).?;
        st.hits += 1;
        st.bytes += @intCast(path.len);
    }

    var checksum: i64 = 0;
    var j: i64 = 0;
    while (j < 4) : (j += 1) {
        const st = counts.get(j).?;
        checksum += st.hits * (j + 1) + st.bytes;
    }

    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n", .{checksum});
    try w.interface.flush();
}
