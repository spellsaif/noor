#include <cmath>
#include <cstdint>
#include <iostream>
#include <vector>

struct Body {
    double x, y, z, vx, vy, vz, mass;
};

static double energy(const std::vector<Body> &bodies) {
    double e = 0.0;
    size_t n = bodies.size();
    for (size_t i = 0; i < n; ++i) {
        e += 0.5 * bodies[i].mass * (bodies[i].vx * bodies[i].vx + bodies[i].vy * bodies[i].vy + bodies[i].vz * bodies[i].vz);
        for (size_t j = i + 1; j < n; ++j) {
            double dx = bodies[i].x - bodies[j].x;
            double dy = bodies[i].y - bodies[j].y;
            double dz = bodies[i].z - bodies[j].z;
            double dist = std::sqrt(dx * dx + dy * dy + dz * dz);
            e -= (bodies[i].mass * bodies[j].mass) / dist;
        }
    }
    return e;
}

int main() {
    const double pi = 3.141592653589793;
    const double solar_mass = 4.0 * pi * pi;
    const double days_per_year = 365.24;

    std::vector<Body> bodies = {
        {0.0, 0.0, 0.0, 0.0, 0.0, 0.0, solar_mass},
        {4.84143144246472090e+00, -1.16032004402742839e+00, -1.03622044471123109e-01,
         1.66007664274403694e-03 * days_per_year, 7.69901118419740425e-03 * days_per_year, -6.90460016972063023e-05 * days_per_year,
         9.54791938424326609e-04 * solar_mass},
        {8.34336671824457987e+00, 4.12479856412430479e+00, -4.03523417114321381e-01,
         -2.76742510726862411e-03 * days_per_year, 4.99852801234917238e-03 * days_per_year, 2.30417297573763929e-05 * days_per_year,
         2.85885980666130812e-04 * solar_mass},
        {1.28943695621391310e+01, -1.51111514016986312e+01, -2.23307578892655734e-01,
         2.96460137564761618e-03 * days_per_year, 2.37847173959480950e-03 * days_per_year, -2.96589568540237556e-05 * days_per_year,
         4.36624404335156298e-05 * solar_mass},
        {1.53796971148509165e+01, -2.59193146099879641e+01, 1.79258772950371181e-01,
         2.68067772490389322e-03 * days_per_year, 1.62824170038242295e-03 * days_per_year, -9.51592254519715870e-05 * days_per_year,
         5.15138902046611451e-05 * solar_mass},
    };

    double px = 0.0, py = 0.0, pz = 0.0;
    for (int i = 0; i < 5; ++i) {
        px += bodies[i].vx * bodies[i].mass;
        py += bodies[i].vy * bodies[i].mass;
        pz += bodies[i].vz * bodies[i].mass;
    }
    bodies[0].vx = -px / solar_mass;
    bodies[0].vy = -py / solar_mass;
    bodies[0].vz = -pz / solar_mass;

    const double dt = 0.01;
    for (int step = 0; step < 5000000; ++step) {
        for (int a = 0; a < 5; ++a) {
            for (int b = a + 1; b < 5; ++b) {
                double dx = bodies[a].x - bodies[b].x;
                double dy = bodies[a].y - bodies[b].y;
                double dz = bodies[a].z - bodies[b].z;
                double dsq = dx * dx + dy * dy + dz * dz;
                double dist = std::sqrt(dsq);
                double mag = dt / (dsq * dist);
                double ma = bodies[a].mass * mag;
                double mb = bodies[b].mass * mag;
                bodies[a].vx -= dx * mb;
                bodies[a].vy -= dy * mb;
                bodies[a].vz -= dz * mb;
                bodies[b].vx += dx * ma;
                bodies[b].vy += dy * ma;
                bodies[b].vz += dz * ma;
            }
        }
        for (int c = 0; c < 5; ++c) {
            bodies[c].x += dt * bodies[c].vx;
            bodies[c].y += dt * bodies[c].vy;
            bodies[c].z += dt * bodies[c].vz;
        }
    }

    int64_t scaled = static_cast<int64_t>(std::floor(energy(bodies) * 1000000.0 + 0.5));
    std::cout << scaled << "\n";
    return 0;
}
