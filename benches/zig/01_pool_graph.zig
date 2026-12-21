const std = @import("std");

const Handle = struct {
    idx: u32,
    gen: u32,
};

const Node = struct {
    val: i64,
    weight: i64,
    next: ?Handle,
};

const Slot = struct {
    gen: u32 = 1,
    occupied: bool = false,
    val: Node = undefined,
};

const Pool = struct {
    slots: std.ArrayList(Slot) = .empty,
    free: std.ArrayList(u32) = .empty,
    count: usize = 0,

    fn deinit(self: *Pool, alloc: std.mem.Allocator) void {
        self.slots.deinit(alloc);
        self.free.deinit(alloc);
    }

    fn insert(self: *Pool, alloc: std.mem.Allocator, v: Node) !Handle {
        self.count += 1;
        if (self.free.items.len > 0) {
            const idx = self.free.pop().?;
            self.slots.items[idx].occupied = true;
            self.slots.items[idx].val = v;
            return .{ .idx = idx, .gen = self.slots.items[idx].gen };
        }
        const idx: u32 = @intCast(self.slots.items.len);
        try self.slots.append(alloc, .{ .gen = 1, .occupied = true, .val = v });
        return .{ .idx = idx, .gen = 1 };
    }

    fn remove(self: *Pool, alloc: std.mem.Allocator, h: Handle) !?Node {
        if (h.idx >= self.slots.items.len) return null;
        var s = &self.slots.items[h.idx];
        if (!s.occupied or s.gen != h.gen) return null;
        s.occupied = false;
        s.gen +%= 1;
        self.count -= 1;
        try self.free.append(alloc, h.idx);
        return s.val;
    }
};

pub fn main(init: std.process.Init) !void {
    const alloc = std.heap.smp_allocator;
    var pool = Pool{};
    defer pool.deinit(alloc);
    var handles: std.ArrayList(Handle) = .empty;
    defer handles.deinit(alloc);

    var prev: ?Handle = null;
    var i: i64 = 0;
    while (i < 400_000) : (i += 1) {
        const h = try pool.insert(alloc, .{
            .val = @rem(i * 13 + 7, 1_000_003),
            .weight = @rem(i, 97) + 1,
            .next = prev,
        });
        prev = h;
        try handles.append(alloc, h);
    }

    var r: usize = 0;
    while (r < 400_000) : (r += 5) {
        _ = try pool.remove(alloc, handles.items[r]);
    }

    var j: i64 = 0;
    while (j < 40_000) : (j += 1) {
        _ = try pool.insert(alloc, .{
            .val = @rem(j * 29 + 3, 1_000_003),
            .weight = @rem(j, 53) + 1,
            .next = null,
        });
    }

    var checksum: i64 = 0;
    var pass: usize = 0;
    while (pass < 300) : (pass += 1) {
        for (pool.slots.items) |*s| {
            if (!s.occupied) continue;
            const v = @rem(s.val.val + s.val.weight, 1_000_003);
            s.val.val = v;
            checksum = @rem(checksum + v, 1_000_000_007);
        }
    }

    var buf: [128]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n{d}\n", .{ pool.count, checksum });
    try w.interface.flush();
}
