const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const alloc = std.heap.smp_allocator;
    var m = std.AutoHashMap(i64, i64).init(alloc);
    defer m.deinit();

    const n: i64 = 200_000;
    var i: i64 = 0;
    while (i < n) : (i += 1) {
        try m.put(i, @rem(i * 17 + 3, 1_000_003));
    }

    var step: i64 = 0;
    while (step < 2_000_000) : (step += 1) {
        const k = @rem(step * 7919, n);
        const delta = @rem(step, 13) + 1;
        const gop = try m.getOrPut(k);
        if (!gop.found_existing) {
            gop.value_ptr.* = 0;
        }
        gop.value_ptr.* = @rem(gop.value_ptr.* + delta, 1_000_003);
    }

    var acc: i64 = 0;
    var q: i64 = 0;
    while (q < n) : (q += 1) {
        if (m.get(q)) |v| {
            acc = @rem(acc + v, 1_000_000_007);
        }
    }

    var buf: [128]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n{d}\n", .{ m.count(), acc });
    try w.interface.flush();
}
