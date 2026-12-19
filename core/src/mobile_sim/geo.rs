use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MobileGeoOverride {
    pub preset: GeoPresetId,
    pub base_latitude: f64,
    pub base_longitude: f64,
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: f64,
    pub random_radius: GeoRandomRadius,
}

impl Default for MobileGeoOverride {
    fn default() -> Self {
        Self {
            preset: GeoPresetId::System,
            base_latitude: MEDAN_BASE_LAT,
            base_longitude: MEDAN_BASE_LON,
            latitude: MEDAN_BASE_LAT,
            longitude: MEDAN_BASE_LON,
            accuracy: 15.0,
            random_radius: GeoRandomRadius::Km5,
        }
    }
}

impl MobileGeoOverride {
    pub fn apply_preset(&mut self, preset: GeoPresetId) {
        self.preset = preset;
        match preset {
            GeoPresetId::System | GeoPresetId::Custom => {}
            GeoPresetId::Medan => {
                self.base_latitude = MEDAN_BASE_LAT;
                self.base_longitude = MEDAN_BASE_LON;
                self.accuracy = 15.0;
                self.randomize_within_radius();
            }
            GeoPresetId::Jakarta => self.set_fixed_base(-6.2088, 106.8456, 15.0),
            GeoPresetId::Surabaya => self.set_fixed_base(-7.2575, 112.7521, 15.0),
            GeoPresetId::Makassar => self.set_fixed_base(-5.1477, 119.4327, 15.0),
            GeoPresetId::Singapore => self.set_fixed_base(1.3521, 103.8198, 15.0),
            GeoPresetId::Tokyo => self.set_fixed_base(35.6762, 139.6503, 15.0),
            GeoPresetId::London => self.set_fixed_base(51.5074, -0.1278, 15.0),
        }
    }

    fn set_fixed_base(&mut self, lat: f64, lon: f64, acc: f64) {
        self.base_latitude = lat;
        self.base_longitude = lon;
        self.latitude = lat;
        self.longitude = lon;
        self.accuracy = acc;
    }

    pub fn set_custom_coords(&mut self, lat: f64, lon: f64, acc: f64) {
        self.preset = GeoPresetId::Custom;
        self.set_fixed_base(lat, lon, acc);
    }

    /// Randomizes active `(latitude, longitude)` within `self.random_radius` around the
    /// active preset or custom base coordinate. If currently on `System`, switches to
    /// `Medan` base before randomizing.
    pub fn randomize_within_radius(&mut self) {
        if self.preset == GeoPresetId::System {
            self.preset = GeoPresetId::Medan;
            self.base_latitude = MEDAN_BASE_LAT;
            self.base_longitude = MEDAN_BASE_LON;
            self.accuracy = 15.0;
        }
        let (u1, u2) = next_unit_pair();
        let (lat, lon) = point_within_radius_m(
            self.base_latitude,
            self.base_longitude,
            self.random_radius.meters(),
            u1,
            u2,
        );
        self.latitude = lat;
        self.longitude = lon;
    }

    pub fn is_overriding(&self) -> bool {
        self.preset != GeoPresetId::System
    }

    pub fn summary_text(&self) -> String {
        if self.preset == GeoPresetId::System {
            "Lokasi Sistem".to_string()
        } else {
            format!(
                "{:.4}, {:.4} | {} m",
                self.latitude,
                self.longitude,
                self.accuracy.round() as i64
            )
        }
    }
}

/// Generates a point uniformly distributed inside a circle of `max_radius_m`
/// meters around `(base_lat, base_lon)` using normalized unit variates `u_dist`
/// and `u_angle` in `[0, 1]`.
pub fn point_within_radius_m(
    base_lat: f64,
    base_lon: f64,
    max_radius_m: f64,
    u_dist: f64,
    u_angle: f64,
) -> (f64, f64) {
    let radius_m = max_radius_m.max(0.0) * u_dist.clamp(0.0, 1.0).sqrt();
    let theta = 2.0 * PI * u_angle.rem_euclid(1.0);
    let ang_dist = radius_m / EARTH_RADIUS_M;

    let lat1 = base_lat.to_radians();
    let lon1 = base_lon.to_radians();
    let sin_lat1 = lat1.sin();
    let cos_lat1 = lat1.cos();
    let sin_ad = ang_dist.sin();
    let cos_ad = ang_dist.cos();

    let sin_lat2 = (sin_lat1 * cos_ad + cos_lat1 * sin_ad * theta.cos()).clamp(-1.0, 1.0);
    let lat2 = sin_lat2.asin();
    let lon2 = lon1 + (theta.sin() * sin_ad * cos_lat1).atan2(cos_ad - sin_lat1 * sin_lat2);

    let mut lon_deg = lon2.to_degrees();
    if lon_deg > 180.0 {
        lon_deg -= 360.0;
    } else if lon_deg < -180.0 {
        lon_deg += 360.0;
    }
    (lat2.to_degrees().clamp(-90.0, 90.0), lon_deg)
}

/// Computes the great-circle Haversine distance in meters between two WGS-84 coordinates.
pub fn haversine_distance_m(lat1_deg: f64, lon1_deg: f64, lat2_deg: f64, lon2_deg: f64) -> f64 {
    let lat1 = lat1_deg.to_radians();
    let lat2 = lat2_deg.to_radians();
    let dlat = (lat2_deg - lat1_deg).to_radians();
    let dlon = (lon2_deg - lon1_deg).to_radians();
    let a = (dlat * 0.5).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon * 0.5).sin().powi(2);
    let c = 2.0 * a.sqrt().clamp(0.0, 1.0).asin();
    EARTH_RADIUS_M * c
}

fn next_unit_pair() -> (f64, f64) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let seq = GEO_RNG_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut x = nanos ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut splitmix = || -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let u1 = ((splitmix() >> 11) as f64) / ((1_u64 << 53) as f64);
    let u2 = ((splitmix() >> 11) as f64) / ((1_u64 << 53) as f64);
    (u1, u2)
}

pub fn randomize_medan_coords() -> (f64, f64) {
    let (u1, u2) = next_unit_pair();
    point_within_radius_m(MEDAN_BASE_LAT, MEDAN_BASE_LON, MEDAN_RANDOM_RADIUS_M, u1, u2)
}