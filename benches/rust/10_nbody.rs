struct Body {
    x: f64, y: f64, z: f64,
    vx: f64, vy: f64, vz: f64,
    mass: f64,
}

fn energy(bodies: &[Body]) -> f64 {
    let mut e = 0.0;
    for i in 0..bodies.len() {
        e += 0.5 * bodies[i].mass * (bodies[i].vx * bodies[i].vx + bodies[i].vy * bodies[i].vy + bodies[i].vz * bodies[i].vz);
        for j in (i + 1)..bodies.len() {
            let dx = bodies[i].x - bodies[j].x;
            let dy = bodies[i].y - bodies[j].y;
            let dz = bodies[i].z - bodies[j].z;
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            e -= (bodies[i].mass * bodies[j].mass) / dist;
        }
    }
    e
}

fn main() {
    let pi = 3.141592653589793_f64;
    let solar_mass = 4.0 * pi * pi;
    let days_per_year = 365.24_f64;

    let mut bodies = vec![
        Body { x: 0.0, y: 0.0, z: 0.0, vx: 0.0, vy: 0.0, vz: 0.0, mass: solar_mass },
        Body {
            x: 4.84143144246472090e+00, y: -1.16032004402742839e+00, z: -1.03622044471123109e-01,
            vx: 1.66007664274403694e-03 * days_per_year, vy: 7.69901118419740425e-03 * days_per_year, vz: -6.90460016972063023e-05 * days_per_year,
            mass: 9.54791938424326609e-04 * solar_mass,
        },
        Body {
            x: 8.34336671824457987e+00, y: 4.12479856412430479e+00, z: -4.03523417114321381e-01,
            vx: -2.76742510726862411e-03 * days_per_year, vy: 4.99852801234917238e-03 * days_per_year, vz: 2.30417297573763929e-05 * days_per_year,
            mass: 2.85885980666130812e-04 * solar_mass,
        },
        Body {
            x: 1.28943695621391310e+01, y: -1.51111514016986312e+01, z: -2.23307578892655734e-01,
            vx: 2.96460137564761618e-03 * days_per_year, vy: 2.37847173959480950e-03 * days_per_year, vz: -2.96589568540237556e-05 * days_per_year,
            mass: 4.36624404335156298e-05 * solar_mass,
        },
        Body {
            x: 1.53796971148509165e+01, y: -2.59193146099879641e+01, z: 1.79258772950371181e-01,
            vx: 2.68067772490389322e-03 * days_per_year, vy: 1.62824170038242295e-03 * days_per_year, vz: -9.51592254519715870e-05 * days_per_year,
            mass: 5.15138902046611451e-05 * solar_mass,
        },
    ];

    let (mut px, mut py, mut pz) = (0.0, 0.0, 0.0);
    for b in &bodies {
        px += b.vx * b.mass;
        py += b.vy * b.mass;
        pz += b.vz * b.mass;
    }
    bodies[0].vx = -px / solar_mass;
    bodies[0].vy = -py / solar_mass;
    bodies[0].vz = -pz / solar_mass;

    let dt = 0.01_f64;
    for _ in 0..5_000_000 {
        for a in 0..5 {
            for b in (a + 1)..5 {
                let dx = bodies[a].x - bodies[b].x;
                let dy = bodies[a].y - bodies[b].y;
                let dz = bodies[a].z - bodies[b].z;
                let dsq = dx * dx + dy * dy + dz * dz;
                let dist = dsq.sqrt();
                let mag = dt / (dsq * dist);
                let ma = bodies[a].mass * mag;
                let mb = bodies[b].mass * mag;
                bodies[a].vx -= dx * mb;
                bodies[a].vy -= dy * mb;
                bodies[a].vz -= dz * mb;
                bodies[b].vx += dx * ma;
                bodies[b].vy += dy * ma;
                bodies[b].vz += dz * ma;
            }
        }
        for c in 0..5 {
            bodies[c].x += dt * bodies[c].vx;
            bodies[c].y += dt * bodies[c].vy;
            bodies[c].z += dt * bodies[c].vz;
        }
    }

    let scaled = (energy(&bodies) * 1_000_000.0 + 0.5).floor() as i64;
    println!("{scaled}");
}
