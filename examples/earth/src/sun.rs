//! Where the sun is, well within a degree, and directions on a globe.

const DAY_MS: f64 = 86_400_000.0;
/// Noon on 1 January 2000, from which astronomers count the days.
const YEAR_2000_MS: f64 = 946_728_000_000.0;

/// A direction from the middle of the earth: x to longitude 0, y to longitude 90, and z to the north.
pub type Direction = [f64; 3];

pub fn direction(latitude: f64, longitude: f64) -> Direction {
    let (sin_lat, cos_lat) = latitude.to_radians().sin_cos();
    let (sin_lon, cos_lon) = longitude.to_radians().sin_cos();
    [cos_lat * cos_lon, cos_lat * sin_lon, sin_lat]
}

pub fn dot(a: Direction, b: Direction) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Where the sun is straight above the ground: latitude and longitude.
pub fn above(at_ms: f64) -> (f64, f64) {
    let days = (at_ms - YEAR_2000_MS) / DAY_MS;
    let mean = (357.529 + 0.985_600_28 * days).to_radians();
    let along = 280.459 + 0.985_647_36 * days;
    let ecliptic = (along + 1.915 * mean.sin() + 0.020 * (2.0 * mean).sin()).to_radians();
    let tilt = (23.439 - 0.000_000_36 * days).to_radians();
    let latitude = (tilt.sin() * ecliptic.sin()).asin().to_degrees();
    let ascension = (tilt.cos() * ecliptic.sin()).atan2(ecliptic.cos()).to_degrees();
    // How far the earth has turned.
    let turned = 280.460_618_37 + 360.985_647_366_29 * days;
    let longitude = (ascension - turned + 180.0).rem_euclid(360.0) - 180.0;
    (latitude, longitude)
}
