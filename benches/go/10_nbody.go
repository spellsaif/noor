package main

import (
	"fmt"
	"math"
)

type Body struct {
	x, y, z, vx, vy, vz, mass float64
}

func energy(bodies []Body) float64 {
	e := 0.0
	for i := 0; i < len(bodies); i++ {
		e += 0.5 * bodies[i].mass * (bodies[i].vx*bodies[i].vx + bodies[i].vy*bodies[i].vy + bodies[i].vz*bodies[i].vz)
		for j := i + 1; j < len(bodies); j++ {
			dx := bodies[i].x - bodies[j].x
			dy := bodies[i].y - bodies[j].y
			dz := bodies[i].z - bodies[j].z
			dist := math.Sqrt(dx*dx + dy*dy + dz*dz)
			e -= (bodies[i].mass * bodies[j].mass) / dist
		}
	}
	return e
}

func main() {
	const pi = 3.141592653589793
	const solarMass = 4.0 * pi * pi
	const daysPerYear = 365.24

	bodies := []Body{
		{0.0, 0.0, 0.0, 0.0, 0.0, 0.0, solarMass},
		{4.84143144246472090e+00, -1.16032004402742839e+00, -1.03622044471123109e-01,
			1.66007664274403694e-03 * daysPerYear, 7.69901118419740425e-03 * daysPerYear, -6.90460016972063023e-05 * daysPerYear,
			9.54791938424326609e-04 * solarMass},
		{8.34336671824457987e+00, 4.12479856412430479e+00, -4.03523417114321381e-01,
			-2.76742510726862411e-03 * daysPerYear, 4.99852801234917238e-03 * daysPerYear, 2.30417297573763929e-05 * daysPerYear,
			2.85885980666130812e-04 * solarMass},
		{1.28943695621391310e+01, -1.51111514016986312e+01, -2.23307578892655734e-01,
			2.96460137564761618e-03 * daysPerYear, 2.37847173959480950e-03 * daysPerYear, -2.96589568540237556e-05 * daysPerYear,
			4.36624404335156298e-05 * solarMass},
		{1.53796971148509165e+01, -2.59193146099879641e+01, 1.79258772950371181e-01,
			2.68067772490389322e-03 * daysPerYear, 1.62824170038242295e-03 * daysPerYear, -9.51592254519715870e-05 * daysPerYear,
			5.15138902046611451e-05 * solarMass},
	}

	var px, py, pz float64
	for i := 0; i < 5; i++ {
		px += bodies[i].vx * bodies[i].mass
		py += bodies[i].vy * bodies[i].mass
		pz += bodies[i].vz * bodies[i].mass
	}
	bodies[0].vx = -px / solarMass
	bodies[0].vy = -py / solarMass
	bodies[0].vz = -pz / solarMass

	const dt = 0.01
	for step := 0; step < 5000000; step++ {
		for a := 0; a < 5; a++ {
			for b := a + 1; b < 5; b++ {
				dx := bodies[a].x - bodies[b].x
				dy := bodies[a].y - bodies[b].y
				dz := bodies[a].z - bodies[b].z
				dsq := dx*dx + dy*dy + dz*dz
				dist := math.Sqrt(dsq)
				mag := dt / (dsq * dist)
				ma := bodies[a].mass * mag
				mb := bodies[b].mass * mag
				bodies[a].vx -= dx * mb
				bodies[a].vy -= dy * mb
				bodies[a].vz -= dz * mb
				bodies[b].vx += dx * ma
				bodies[b].vy += dy * ma
				bodies[b].vz += dz * ma
			}
		}
		for c := 0; c < 5; c++ {
			bodies[c].x += dt * bodies[c].vx
			bodies[c].y += dt * bodies[c].vy
			bodies[c].z += dt * bodies[c].vz
		}
	}

	scaled := int64(math.Floor(energy(bodies)*1000000.0 + 0.5))
	fmt.Println(scaled)
}
