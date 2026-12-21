const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const alloc = std.heap.smp_allocator;
    const n: usize = 1_000_000;
    const a = try alloc.alloc(i64, n);
    defer alloc.free(a);

    var s: i64 = 42;
    for (0..n) |i| {
        s = @rem(s * 1103515245 + 12345, 2147483648);
        a[i] = s;
    }

    var stack_lo: [128]isize = undefined;
    var stack_hi: [128]isize = undefined;
    var sp: usize = 0;
    stack_lo[sp] = 0;
    stack_hi[sp] = @intCast(n - 1);
    sp += 1;

    while (sp > 0) {
        sp -= 1;
        var lo = stack_lo[sp];
        var hi = stack_hi[sp];
        while (lo < hi) {
            const mid = lo + @divTrunc(hi - lo, 2);
            const pivot = a[@intCast(mid)];
            var l = lo;
            var r = hi;
            while (l <= r) {
                while (a[@intCast(l)] < pivot) l += 1;
                while (a[@intCast(r)] > pivot) r -= 1;
                if (l <= r) {
                    const tmp = a[@intCast(l)];
                    a[@intCast(l)] = a[@intCast(r)];
                    a[@intCast(r)] = tmp;
                    l += 1;
                    r -= 1;
                }
            }
            if (r - lo < hi - l) {
                if (l < hi) {
                    stack_lo[sp] = l;
                    stack_hi[sp] = hi;
                    sp += 1;
                }
                hi = r;
            } else {
                if (lo < r) {
                    stack_lo[sp] = lo;
                    stack_hi[sp] = r;
                    sp += 1;
                }
                lo = l;
            }
        }
    }

    var checksum: i64 = 0;
    for (0..n) |k| {
        if (k > 0 and a[k] < a[k - 1]) {
            var buf: [32]u8 = undefined;
            var w = std.Io.File.stdout().writer(init.io, &buf);
            try w.interface.print("-1\n", .{});
            try w.interface.flush();
            return;
        }
        checksum = @rem(checksum + @rem(a[k], 1000003) * (@as(i64, @intCast(k)) + 1), 1000000007);
    }

    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n", .{checksum});
    try w.interface.flush();
}
