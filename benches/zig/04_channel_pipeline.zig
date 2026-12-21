const std = @import("std");

const BoundedChannel = struct {
    mutex: std.Io.Mutex = .init,
    not_empty: std.Io.Condition = .init,
    not_full: std.Io.Condition = .init,
    buf: [64]i64 = undefined,
    head: usize = 0,
    len: usize = 0,
    senders: usize = 2,
    closed: bool = false,

    fn send(self: *BoundedChannel, io: std.Io, v: i64) void {
        self.mutex.lockUncancelable(io);
        defer self.mutex.unlock(io);
        while (self.len == self.buf.len and !self.closed) {
            self.not_full.waitUncancelable(io, &self.mutex);
        }
        if (self.closed) return;
        self.buf[(self.head + self.len) % self.buf.len] = v;
        self.len += 1;
        self.not_empty.signal(io);
    }

    fn closeSender(self: *BoundedChannel, io: std.Io) void {
        self.mutex.lockUncancelable(io);
        defer self.mutex.unlock(io);
        self.senders -= 1;
        if (self.senders == 0) {
            self.closed = true;
            self.not_empty.broadcast(io);
            self.not_full.broadcast(io);
        }
    }

    fn recv(self: *BoundedChannel, io: std.Io) ?i64 {
        self.mutex.lockUncancelable(io);
        defer self.mutex.unlock(io);
        while (self.len == 0 and !self.closed) {
            self.not_empty.waitUncancelable(io, &self.mutex);
        }
        if (self.len == 0) return null;
        const v = self.buf[self.head];
        self.head = (self.head + 1) % self.buf.len;
        self.len -= 1;
        self.not_full.signal(io);
        return v;
    }
};

fn producer(ch: *BoundedChannel, io: std.Io) void {
    var i: i64 = 1;
    while (i <= 200_000) : (i += 1) {
        ch.send(io, i);
    }
    ch.closeSender(io);
}

pub fn main(init: std.process.Init) !void {
    var ch = BoundedChannel{};
    const p1 = try std.Thread.spawn(.{}, producer, .{ &ch, init.io });
    const p2 = try std.Thread.spawn(.{}, producer, .{ &ch, init.io });

    var total: i64 = 0;
    while (ch.recv(init.io)) |v| {
        total += v;
    }
    p1.join();
    p2.join();

    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n", .{total});
    try w.interface.flush();
}
