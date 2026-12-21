const std = @import("std");

const Body = struct {
    x: f64, y: f64, z: f64,
    vx: f64, vy: f64, vz: f64,
    mass: f64,
};

fn energy(bodies: []const Body) f64 {
    var e: f64 = 0.0;
    for (0..bodies.len) |i| {
        e += 0.5 * bodies[i].mass * (bodies[i].vx * bodies[i].vx + bodies[i].vy * bodies[i].vy + bodies[i].vz * bodies[i].vz);
        var j = i + 1;
        while (j < bodies.len) : (j += 1) {
            const dx = bodies[i].x - bodies[j].x;
            const dy = bodies[i].y - bodies[j].y;
            const dz = bodies[i].z - bodies[j].z;
            const dist = @sqrt(dx * dx + dy * dy + dz * dz);
            e -= (bodies[i].mass * bodies[j].mass) / dist;
        }
    }
    return e;
}

pub fn main(init: std.process.Init) !void {
    const pi: f64 = 3.141592653589793;
    const solar_mass: f64 = 4.0 * pi * pi;
    const days_per_year: f64 = 365.24;

    var bodies = [_]Body{
        .{ .x = 0.0, .y = 0.0, .z = 0.0, .vx = 0.0, .vy = 0.0, .vz = 0.0, .mass = solar_mass },
        .{ .x = 4.84143144246472090e+00, .y = -1.16032004402742839e+00, .z = -1.03622044471123109e-01,
           .vx = 1.66007664274403694e-03 * days_per_year, .vy = 7.69901118419740425e-03 * days_per_year, .vz = -6.90460016972063023e-05 * days_per_year,
           .mass = 9.54791938424326609e-04 * solar_mass },
        .{ .x = 8.34336671824457987e+00, .y = 4.12479856412430479e+00, .z = -4.03523417114321381e-01,
           .vx = -2.76742510726862411e-03 * days_per_year, .vy = 4.99852801234917238e-03 * days_per_year, .vz = 2.30417297573763929e-05 * days_per_year,
           .mass = 2.85885980666130812e-04 * solar_mass },
        .{ .x = 1.28943695621391310e+01, .y = -1.51111514016986312e+01, .z = -2.23307578892655734e-01,
           .vx = 2.96460137564761618e-03 * days_per_year, .vy = 2.37847173959480950e-03 * days_per_year, .vz = -2.96589568540237556e-05 * days_per_year,
           .mass = 4.36624404335156298e-05 * solar_mass },
        .{ .x = 1.53796971148509165e+01, .y = -2.59193146099879641e+01, .z = 1.79258772950371181e-01,
           .vx = 2.68067772490389322e-03 * days_per_year, .vy = 1.62824170038242295e-03 * days_per_year, .vz = -9.51592254519715870e-05 * days_per_year,
           .mass = 5.15138902046611451e-05 * solar_mass },
    };

    var px: f64 = 0.0;
    var py: f64 = 0.0;
    var pz: f64 = 0.0;
    for (bodies) |b| {
        px += b.vx * b.mass;
        py += b.vy * b.mass;
        pz += b.vz * b.mass;
    }
    bodies[0].vx = -px / solar_mass;
    bodies[0].vy = -py / solar_mass;
    bodies[0].vz = -pz / solar_mass;

    const dt: f64 = 0.01;
    var step: usize = 0;
    while (step < 5_000_000) : (step += 1) {
        for (0..5) |a| {
            var b = a + 1;
            while (b < 5) : (b += 1) {
                const dx = bodies[a].x - bodies[b].x;
                const dy = bodies[a].y - bodies[b].y;
                const dz = bodies[a].z - bodies[b].z;
                const dsq = dx * dx + dy * dy + dz * dz;
                const dist = @sqrt(dsq);
                const mag = dt / (dsq * dist);
                const ma = bodies[a].mass * mag;
                const mb = bodies[b].mass * mag;
                bodies[a].vx -= dx * mb;
                bodies[a].vy -= dy * mb;
                bodies[a].vz -= dz * mb;
                bodies[b].vx += dx * ma;
                bodies[b].vy += dy * ma;
                bodies[b].vz += dz * ma;
            }
        }
        for (0..5) |c| {
            bodies[c].x += dt * bodies[c].vx;
            bodies[c].y += dt * bodies[c].vy;
            bodies[c].z += dt * bodies[c].vz;
        }
    }

    const scaled: i64 = @intFromFloat(@floor(energy(&bodies) * 1_000_000.0 + 0.5));
    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(init.io, &buf);
    try w.interface.print("{d}\n", .{scaled});
    try w.interface.flush();
}
