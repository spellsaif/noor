const std = @import("std");

pub fn main(init: std.process.Init) !void {
    const alloc = std.heap.smp_allocator;
    const n: usize = 20_000_000;
    const is_prime = try alloc.alloc(u8, n + 1);
    defer alloc.free(is_prime);
    @memset(is_prime, 1);
    is_prime[0] = 0;
    is_prime[1] = 0;

    var p: usize = 2;
    while (p * p <= n) : (p += 1) {
        if (is_prime[p] != 0) {
            var m = p * p;
            while (m <= n) : (m += p) {
                is_prime[m] = 0;
            }
        }
    }

    var count: i64 = 0;
    var sum: i64 = 0;
    var k: usize = 2;
    while (k <= n) : (k += 1) {
        if (is_prime[k] != 0) {
            count += 1;
            sum += @intCast(k);
        }
    }

    var buf: [128]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n{d}\n", .{ count, sum });
    try w.interface.flush();
}
