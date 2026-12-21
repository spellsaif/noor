const std = @import("std");

const Span = struct {
    start: i64,
    len: i64,
};

const Tok = struct {
    kind: i64,
    span: Span,
};

pub fn main(init: std.process.Init) !void {
    const seed = "token-payload-benchmark-over-twenty-three-bytes-alpha-beta-gamma-delta";
    var checksum: i64 = 0;

    var iter: usize = 0;
    while (iter < 4000) : (iter += 1) {
        var arena = std.heap.ArenaAllocator.init(std.heap.smp_allocator);
        defer arena.deinit();
        const alloc = arena.allocator();

        var str_off: i64 = 0;
        var toks: std.ArrayList(*Tok) = .empty;
        var j: i64 = 0;
        while (j < 200) : (j += 1) {
            const copy = try alloc.dupe(u8, seed);
            const sp = Span{ .start = str_off, .len = @intCast(copy.len) };
            str_off += @intCast(copy.len);
            const t = try alloc.create(Tok);
            t.* = .{ .kind = @rem(j, 7), .span = sp };
            try toks.append(alloc, t);
        }
        for (toks.items) |t| {
            checksum = @rem(checksum + t.kind + t.span.len + @rem(t.span.start, 17), 1_000_000_007);
        }
    }

    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n", .{checksum});
    try w.interface.flush();
}
