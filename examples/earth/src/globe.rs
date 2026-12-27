//! Draws the globe, pixel by pixel: the sea and the land in the light of the sun, the cities that shine at
//! night, the air around it, and the stars.

use crate::cities::{self, City};
use crate::sun::{Direction, above, direction, dot};

/// One bit for each quarter of a degree, from the north and the date line.
const LAND: &[u8] = include_bytes!("../data/land.bin");
const LAND_SIZE: (usize, usize) = (1440, 720);
const CELLS: f64 = 4.0;

/// The color of the land changes slowly, so it is only computed at the corners of a wide net.
const SOIL_STEP: f64 = 3.0;
const SOIL_SIZE: (usize, usize) = (121, 61);

type Color = [f64; 3];

const SPACE: Color = [7.0, 10.0, 20.0];
const AIR: Color = [92.0, 160.0, 255.0];
const DEEP: Color = [16.0, 58.0, 112.0];
const SHORE: Color = [34.0, 98.0, 160.0];
const FOREST: Color = [70.0, 122.0, 74.0];
const DESERT: Color = [196.0, 170.0, 112.0];
const NORTH: Color = [118.0, 136.0, 104.0];
const ICE: Color = [232.0, 240.0, 246.0];
const LAMPS: Color = [255.0, 196.0, 104.0];
const CHOSEN: Color = [255.0, 92.0, 72.0];

/// A globe in the middle of a picture with this width and height.
pub struct Globe {
    size: (i32, i32),
    radius: f64,
    /// Where the right, the top and the front of the picture point to.
    right: Direction,
    top: Direction,
    front: Direction,
    sun: Direction,
    soil: Vec<Color>,
}

impl Globe {
    pub fn new(size: (i32, i32), (latitude, longitude): (f64, f64), at_ms: f64) -> Globe {
        let (sun_latitude, sun_longitude) = above(at_ms);
        Globe {
            size,
            radius: f64::from(size.0.min(size.1)) * 0.46,
            right: direction(0.0, longitude + 90.0),
            top: direction(latitude + 90.0, longitude),
            front: direction(latitude, longitude),
            sun: direction(sun_latitude, sun_longitude),
            soil: soils(),
        }
    }

    pub fn draw(&self, chosen: &[City]) -> Vec<u32> {
        let mut picture = Vec::with_capacity((self.size.0 * self.size.1) as usize);
        for y in 0..self.size.1 {
            for x in 0..self.size.0 {
                picture.push(self.pixel(x, y));
            }
        }
        for city in cities::all() {
            self.lamp(&mut picture, &city);
        }
        for city in chosen {
            self.pin(&mut picture, city);
        }
        picture.into_iter().map(to_number).collect()
    }

    fn middle(&self) -> (f64, f64) {
        (f64::from(self.size.0) / 2.0, f64::from(self.size.1) / 2.0)
    }

    fn pixel(&self, x: i32, y: i32) -> Color {
        let (middle, height) = self.middle();
        let x = (f64::from(x) + 0.5 - middle) / self.radius;
        let y = (height - f64::from(y) - 0.5) / self.radius;
        let square = x * x + y * y;
        // How much of the pixel the globe covers.
        let cover = ((1.0 - square.sqrt()) * self.radius + 0.5).clamp(0.0, 1.0);
        let outside = if cover < 1.0 { self.sky(x, y, square) } else { SPACE };
        if cover == 0.0 {
            return outside;
        }
        let z = (1.0 - square).max(0.0).sqrt();
        mix(outside, self.ground(self.place(x, y, z), z), cover)
    }

    /// A direction in the picture as one on the earth.
    fn place(&self, x: f64, y: f64, z: f64) -> Direction {
        let along = |axis: usize| x * self.right[axis] + y * self.top[axis] + z * self.front[axis];
        [along(0), along(1), along(2)]
    }

    /// Space, with the air as a thin light on the side of the sun.
    fn sky(&self, x: f64, y: f64, square: f64) -> Color {
        let distance = square.sqrt();
        let light = dot(self.place(x / distance, y / distance, 0.0), self.sun);
        let glow = (-(distance - 1.0).max(0.0) * 26.0).exp() * smooth(-0.35, 0.5, light);
        add(mix(SPACE, AIR, glow * 0.75), self.star(x, y))
    }

    /// Stars at places that look like chance, and are always the same.
    fn star(&self, x: f64, y: f64) -> f64 {
        let (x, y) = ((x * self.radius) as i64, (y * self.radius) as i64);
        let number = (x * 73_856_093) ^ (y * 19_349_663);
        let number = (number ^ (number >> 13)).wrapping_mul(1_274_126_177).rem_euclid(100_000);
        if number < 160 { 40.0 + number as f64 } else { 0.0 }
    }

    fn ground(&self, place: Direction, z: f64) -> Color {
        let latitude = place[2].clamp(-1.0, 1.0).asin().to_degrees();
        let longitude = place[1].atan2(place[0]).to_degrees();
        let land = land(latitude, longitude);
        let sea = mix(DEEP, SHORE, z * 0.6);
        let color = if land > 0.0 { mix(sea, self.soil(latitude, longitude), land) } else { sea };
        let light = dot(place, self.sun);
        let day = smooth(-0.12, 0.22, light);
        // The night is blue and not black, so that one still sees where the land is.
        let night = mix([9.0, 16.0, 38.0], [22.0, 33.0, 60.0], land);
        let lit = scale(color, 0.62 + 0.5 * light.max(0.0));
        let shine = self.shine(place, light) * (1.0 - land);
        let color = add(mix(night, lit, day), shine);
        // Near the edge one looks through more air.
        let air = (1.0 - z).powi(3) * (0.12 + 0.68 * day);
        mix(color, AIR, air)
    }

    /// The color of the land at a place, between those of the four corners around it.
    fn soil(&self, latitude: f64, longitude: f64) -> Color {
        let (x, y) = ((longitude + 180.0) / SOIL_STEP, (90.0 - latitude) / SOIL_STEP);
        let (left, up) = ((x as usize).min(SOIL_SIZE.0 - 2), (y as usize).min(SOIL_SIZE.1 - 2));
        let (right, down) = (x - left as f64, y - up as f64);
        let corner =
            |over: usize, below: usize| self.soil[(up + below) * SOIL_SIZE.0 + left + over];
        let above = mix(corner(0, 0), corner(1, 0), right);
        mix(above, mix(corner(0, 1), corner(1, 1), right), down)
    }

    /// The sun in the sea.
    fn shine(&self, place: Direction, light: f64) -> f64 {
        if light <= 0.0 {
            return 0.0;
        }
        let mirrored = 2.0 * light * dot(place, self.front) - dot(self.sun, self.front);
        mirrored.max(0.0).powi(24) * 70.0
    }

    /// The place of a city in the picture, unless it is on the other side.
    fn spot(&self, city: &City) -> Option<(f64, f64, Direction)> {
        let place = direction(city.latitude, city.longitude);
        let (middle, height) = self.middle();
        let x = middle + dot(place, self.right) * self.radius;
        let y = height - dot(place, self.top) * self.radius;
        (dot(place, self.front) > 0.08).then_some((x, y, place))
    }

    /// The light of a city at night.
    fn lamp(&self, picture: &mut [Color], city: &City) {
        let Some((x, y, place)) = self.spot(city) else { return };
        let night = 1.0 - smooth(-0.2, 0.0, dot(place, self.sun));
        if night > 0.0 {
            let strength = (city.people / 900.0).powf(0.45).clamp(0.3, 2.2) * night;
            let size = self.radius / 210.0;
            self.dot(picture, (x, y), 3.0 * size, |distance| {
                let near = distance / size;
                (LAMPS, strength * (-near * near / 1.6).exp())
            });
        }
    }

    /// A mark on a city that the person chose, by day and by night.
    fn pin(&self, picture: &mut [Color], city: &City) {
        let Some((x, y, _)) = self.spot(city) else { return };
        let radius = self.radius / 48.0;
        self.dot(picture, (x, y), radius, |distance| {
            let color = if distance < radius * 0.62 { CHOSEN } else { [255.0; 3] };
            (color, (radius - distance + 0.5).clamp(0.0, 1.0))
        });
    }

    /// Paints around a point, as far as `reach`. `paint` gives the color for a distance, and how much of it.
    fn dot(
        &self,
        picture: &mut [Color],
        (x, y): (f64, f64),
        reach: f64,
        paint: impl Fn(f64) -> (Color, f64),
    ) {
        let reach = reach.ceil() as i32;
        for row in y as i32 - reach..=y as i32 + reach {
            for column in x as i32 - reach..=x as i32 + reach {
                if row < 0 || column < 0 || row >= self.size.1 || column >= self.size.0 {
                    continue;
                }
                let (over, down) = (f64::from(column) + 0.5 - x, f64::from(row) + 0.5 - y);
                let (color, strength) = paint(over.hypot(down));
                let pixel = &mut picture[(row * self.size.0 + column) as usize];
                *pixel = mix(*pixel, color, strength.min(1.0));
            }
        }
    }
}

/// How much of a place is land, from 0 to 1.
fn land(latitude: f64, longitude: f64) -> f64 {
    // One cell more, so that the numbers are never negative.
    let x = (longitude + 180.0) * CELLS + 0.5;
    let y = (90.0 - latitude) * CELLS + 0.5;
    let (left, up) = (x as usize, y as usize);
    let bit = |over: usize, below: usize| {
        let column = (left + over + LAND_SIZE.0 - 1) % LAND_SIZE.0;
        let row = (up + below).clamp(1, LAND_SIZE.1) - 1;
        let place = row * LAND_SIZE.0 + column;
        LAND[place / 8] >> (7 - place % 8) & 1
    };
    let corners = [bit(0, 0), bit(1, 0), bit(0, 1), bit(1, 1)];
    // Most places are far from a coast.
    if corners.iter().all(|bit| *bit == corners[0]) {
        return f64::from(corners[0]);
    }
    let [a, b, c, d] = corners.map(f64::from);
    let (right, down) = (x - left as f64, y - up as f64);
    let above = a + (b - a) * right;
    above + (c + (d - c) * right - above) * down
}

fn soils() -> Vec<Color> {
    let corners = (0..SOIL_SIZE.0 * SOIL_SIZE.1).map(|at| (at % SOIL_SIZE.0, at / SOIL_SIZE.0));
    let place = |(x, y)| (90.0 - y as f64 * SOIL_STEP, x as f64 * SOIL_STEP - 180.0);
    corners.map(place).map(|(latitude, longitude)| soil(latitude, longitude)).collect()
}

/// The color of the land. The large deserts and the ice are where they are, and the rest is green.
fn soil(latitude: f64, longitude: f64) -> Color {
    let dry = |(north, west): (f64, f64), (height, width): (f64, f64)| {
        let (up, over) = ((latitude - north) / height, (longitude - west) / width);
        (-(up * up + over * over)).exp()
    };
    let deserts = [
        dry((23.0, 10.0), (9.0, 26.0)),   // Sahara
        dry((24.0, 48.0), (10.0, 14.0)),  // Arabia
        dry((40.0, 75.0), (8.0, 32.0)),   // Central Asia
        dry((-25.0, 132.0), (8.0, 14.0)), // Australia
        dry((-23.0, 19.0), (7.0, 7.0)),   // Namib and Kalahari
        dry((34.0, -110.0), (8.0, 9.0)),  // North America
        dry((-30.0, -69.0), (16.0, 4.0)), // Atacama and Patagonia
    ];
    let desert = deserts.into_iter().fold(0.0, f64::max).min(1.0);
    let green = mix(FOREST, NORTH, smooth(48.0, 68.0, latitude.abs()));
    let greenland = dry((74.0, -41.0), (11.0, 17.0));
    let polar = smooth(74.0, 80.0, latitude).max(smooth(-60.0, -66.0, latitude));
    mix(mix(green, DESERT, desert), ICE, polar.max(smooth(0.3, 0.6, greenland)))
}

/// From 0 at `from` to 1 at `to`, without an edge.
fn smooth(from: f64, to: f64, value: f64) -> f64 {
    let part = ((value - from) / (to - from)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

fn mix(from: Color, to: Color, part: f64) -> Color {
    [0, 1, 2].map(|at| from[at] + (to[at] - from[at]) * part)
}

fn scale(color: Color, by: f64) -> Color {
    color.map(|part| part * by)
}

fn add(color: Color, light: f64) -> Color {
    color.map(|part| part + light)
}

fn to_number(color: Color) -> u32 {
    color.into_iter().fold(0, |number, part| number << 8 | part.clamp(0.0, 255.0) as u32)
}
