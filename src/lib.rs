//! SideNav address search: a thin layer over [tachyon](https://github.com/marselnenaj/tachyon).
//!
//! One read-only, memory-mapped index file per region (`.idx`, built by `tachyon build --pbf`) next to the router's
//! `.snr`. A search returns [`Place`]s; [`Place::destination`] gives what the router needs: the point to drive to
//! and the street the route must end on (`sidenav_router::Options::target_street`).
//!
//! Why tachyon's points suit side-of-street routing: for a house number it returns the address node when there is
//! one (it sits at the entrance or the front of the building), not the building's centre, which is often closer to a
//! driveway or a back street than to the street of the address.
use serde::Deserialize;
use std::path::Path;
use tachyon::search::Query;
use tachyon::world::World;

/// What a search result is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A house number on a street.
    Address,
    /// A street (the point is a node on it).
    Street,
    /// A town, village, district or other place.
    Locality,
    /// Anything else: a shop, school, station, park.
    Poi,
}

#[derive(Clone, Debug)]
pub struct Place {
    pub kind: Kind,
    pub lat: f64,
    pub lon: f64,
    /// Name of the place or POI; for an address or a street, the street.
    pub name: String,
    /// The street the place is on: the address's street, a POI's `addr:street`, or the street itself.
    pub street: Option<String>,
    pub housenumber: Option<String>,
    pub postcode: Option<String>,
    pub city: Option<String>,
    /// OpenStreetMap key=value of the object (e.g. `highway=primary`, `amenity=school`).
    pub osm_tag: String,
}

impl Place {
    /// One line for a list: "Plinganserstraße 134, 81369 München".
    pub fn label(&self) -> String {
        let first = match (&self.street, &self.housenumber) {
            (Some(s), Some(n)) if self.kind == Kind::Address => format!("{s} {n}"),
            _ => self.name.clone(),
        };
        let town: Vec<&str> = [self.postcode.as_deref(), self.city.as_deref()].into_iter().flatten().collect();
        if town.is_empty() {
            first
        } else {
            format!("{first}, {}", town.join(" "))
        }
    }

    /// The router's destination: the point, and the street to arrive on. Localities have no street (the route ends
    /// wherever the point is nearest).
    pub fn destination(&self) -> Destination {
        let street = match self.kind {
            Kind::Locality => None,
            _ => self.street.clone(),
        };
        Destination { lat: self.lat, lon: self.lon, target_street: street }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Destination {
    pub lat: f64,
    pub lon: f64,
    pub target_street: Option<String>,
}

pub struct Index {
    world: World,
}

impl Index {
    /// Opens one `.idx` file, or every `*.idx` in a directory (several regions).
    pub fn open(path: &Path) -> Result<Index, String> {
        Ok(Index { world: World::open(path)? })
    }

    /// Searches as the user types. `near` (lat, lon), usually the current position, ranks nearby results first.
    /// `lang` picks name translations ("de", "en"; "" for the local names).
    pub fn search(&self, text: &str, near: Option<(f64, f64)>, limit: usize, lang: &str) -> Vec<Place> {
        let q = Query {
            q: text.to_string(),
            lat: near.map(|p| p.0),
            lon: near.map(|p| p.1),
            limit: limit.max(1),
            typos: true,
            ..Default::default()
        };
        let hits = self.world.search(&q);
        places_from_json(&self.world.photon_json(&hits, lang))
    }

    /// What is at a point (for "drive to where I tapped on the map"), nearest first.
    pub fn reverse(&self, lat: f64, lon: f64, limit: usize, lang: &str) -> Vec<Place> {
        let hits = self.world.reverse(lon, lat, limit.max(1), 0.5);
        places_from_json(&self.world.photon_json(&hits, lang))
    }
}

// tachyon's public answer format is Photon's GeoJSON; reading it keeps this crate off tachyon's internals.
#[derive(Deserialize)]
struct Collection {
    features: Vec<Feature>,
}
#[derive(Deserialize)]
struct Feature {
    geometry: Geometry,
    properties: Props,
}
#[derive(Deserialize)]
struct Geometry {
    coordinates: [f64; 2],
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Props {
    name: Option<String>,
    street: Option<String>,
    housenumber: Option<String>,
    postcode: Option<String>,
    city: Option<String>,
    osm_key: String,
    osm_value: String,
    #[serde(rename = "type")]
    kind: String,
}

fn places_from_json(json: &str) -> Vec<Place> {
    let Ok(c) = serde_json::from_str::<Collection>(json) else { return Vec::new() };
    c.features.into_iter().map(place_of).collect()
}

fn place_of(f: Feature) -> Place {
    let p = f.properties;
    let kind = match p.kind.as_str() {
        "house" if p.housenumber.is_some() && p.name.is_none() => Kind::Address,
        "street" => Kind::Street,
        "city" | "district" | "locality" | "county" | "state" | "country" => Kind::Locality,
        _ => Kind::Poi,
    };
    let street = match kind {
        Kind::Street => p.name.clone(),
        _ => p.street.clone(),
    };
    let name = p.name.or_else(|| street.clone()).unwrap_or_default();
    Place {
        kind,
        lon: f.geometry.coordinates[0],
        lat: f.geometry.coordinates[1],
        name,
        street,
        housenumber: p.housenumber,
        postcode: p.postcode,
        city: p.city,
        osm_tag: format!("{}={}", p.osm_key, p.osm_value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_and_street_give_a_target_street() {
        let json = r#"{"features":[
          {"geometry":{"coordinates":[11.54045,48.1028],"type":"Point"},"properties":{"city":"München","housenumber":"134",
           "osm_key":"place","osm_value":"house","postcode":"81369","street":"Plinganserstraße","type":"house"}},
          {"geometry":{"coordinates":[11.54007,48.10714],"type":"Point"},"properties":{"name":"Plinganserstraße",
           "osm_key":"highway","osm_value":"primary","type":"street"}},
          {"geometry":{"coordinates":[10.87,48.05],"type":"Point"},"properties":{"name":"Landsberg am Lech","osm_key":"place",
           "osm_value":"town","type":"city"}}],"type":"FeatureCollection"}"#;
        let p = places_from_json(json);
        assert_eq!(p[0].kind, Kind::Address);
        assert_eq!(p[0].label(), "Plinganserstraße 134, 81369 München");
        assert_eq!(
            p[0].destination(),
            Destination { lat: 48.1028, lon: 11.54045, target_street: Some("Plinganserstraße".into()) }
        );
        assert_eq!(p[1].kind, Kind::Street);
        assert_eq!(p[1].destination().target_street.as_deref(), Some("Plinganserstraße"));
        assert_eq!(p[2].kind, Kind::Locality);
        assert_eq!(p[2].destination().target_street, None);
    }
}
