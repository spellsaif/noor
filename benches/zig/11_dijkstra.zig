const std = @import("std");

fn heapPush(alloc: std.mem.Allocator, hd: *std.ArrayList(i64), hn: *std.ArrayList(usize), d: i64, u: usize) !void {
    try hd.append(alloc, d);
    try hn.append(alloc, u);
    var idx = hd.items.len - 1;
    while (idx > 0) {
        const parent = (idx - 1) / 2;
        if (hd.items[parent] <= hd.items[idx]) break;
        std.mem.swap(i64, &hd.items[parent], &hd.items[idx]);
        std.mem.swap(usize, &hn.items[parent], &hn.items[idx]);
        idx = parent;
    }
}

fn heapPop(hd: *std.ArrayList(i64), hn: *std.ArrayList(usize)) void {
    const last = hd.items.len - 1;
    hd.items[0] = hd.items[last];
    hn.items[0] = hn.items[last];
    _ = hd.pop();
    _ = hn.pop();
    const n = hd.items.len;
    var idx: usize = 0;
    while (true) {
        const left = idx * 2 + 1;
        const right = left + 1;
        var smallest = idx;
        if (left < n and hd.items[left] < hd.items[smallest]) smallest = left;
        if (right < n and hd.items[right] < hd.items[smallest]) smallest = right;
        if (smallest == idx) break;
        std.mem.swap(i64, &hd.items[idx], &hd.items[smallest]);
        std.mem.swap(usize, &hn.items[idx], &hn.items[smallest]);
        idx = smallest;
    }
}

pub fn main(init: std.process.Init) !void {
    const alloc = std.heap.smp_allocator;
    const v_count: usize = 50_000;
    const deg: usize = 6;
    const to = try alloc.alloc(usize, v_count * deg);
    defer alloc.free(to);
    const wt = try alloc.alloc(i64, v_count * deg);
    defer alloc.free(wt);

    for (0..v_count) |u| {
        for (0..deg) |k| {
            const idx = u * deg + k;
            const ui: i64 = @intCast(u);
            const ki: i64 = @intCast(k);
            to[idx] = @intCast(@rem(ui * 7919 + ki * 104729 + 13, @as(i64, v_count)));
            wt[idx] = @rem(ui + ki * 17, 97) + 1;
        }
    }

    const inf: i64 = 1_000_000_000_000;
    const dist = try alloc.alloc(i64, v_count);
    defer alloc.free(dist);
    @memset(dist, inf);
    dist[0] = 0;

    var hd: std.ArrayList(i64) = .empty;
    defer hd.deinit(alloc);
    var hn: std.ArrayList(usize) = .empty;
    defer hn.deinit(alloc);
    try heapPush(alloc, &hd, &hn, 0, 0);

    while (hd.items.len > 0) {
        const d = hd.items[0];
        const cur = hn.items[0];
        heapPop(&hd, &hn);
        if (d > dist[cur]) continue;
        const base = cur * deg;
        for (0..deg) |k| {
            const nxt = to[base + k];
            const nd = d + wt[base + k];
            if (nd < dist[nxt]) {
                dist[nxt] = nd;
                try heapPush(alloc, &hd, &hn, nd, nxt);
            }
        }
    }

    var reached: i64 = 0;
    var checksum: i64 = 0;
    for (dist) |d| {
        if (d < inf) {
            reached += 1;
            checksum = @rem(checksum + d, 1_000_000_007);
        }
    }

    var buf: [128]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n{d}\n", .{ reached, checksum });
    try w.interface.flush();
}
