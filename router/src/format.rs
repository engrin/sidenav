//! The `.snr` data file: one read-only, little-endian file, read through mmap without parsing.
//!
//! Layout: a 64-byte header, a section table (offset u64, byte length u64 per section), then the sections, each
//! starting on an 8-byte boundary. Every section is a flat array of i32/u32 (or bytes for names).
//!
//! Directed edge id = edge * 2 + dir, dir 0 = from -> to, dir 1 = to -> from.

use crate::geo::P;
use memmap2::Mmap;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

pub const MAGIC: &[u8; 8] = b"SIDENAV\0";
/// 6: `EdgeInfo::destination` (bit 26 of the edge info), the lane sections (`S_LANE_*`) and the postcode sections
/// (`S_POST_*`); a format-5 file lacks them and is refused, not misread.
/// 7: signposts, the motorway junctions (`S_JUNC_*`: exit number and name) and the ways' destination tags
/// (`S_SIGN_*`). A format-6 file is still read, as one without signposts (its first [`NSEC_6`] sections are the same).
pub const VERSION: u32 = 7;
/// The sections of a format-6 file.
pub const NSEC_6: usize = 30;
const HEADER: usize = 64;

pub const S_NODE_LAT: usize = 0; // i32[n] degrees * 1e7
pub const S_NODE_LON: usize = 1; // i32[n]
pub const S_FIRST_OUT: usize = 2; // u32[n+1] index into S_OUT
pub const S_OUT: usize = 3; // u32[] allowed directed edges leaving each node
pub const S_EDGE_FROM: usize = 4; // u32[m]
pub const S_EDGE_TO: usize = 5; // u32[m]
pub const S_EDGE_LEN: usize = 6; // u32[m] length in decimetres
pub const S_EDGE_INFO: usize = 7; // u32[m] packed, see EdgeInfo
pub const S_EDGE_NAME: usize = 8; // u32[m] index into names, 0 = none
pub const S_EDGE_REF: usize = 9; // u32[m] index into names (road number), 0 = none
pub const S_GEOM_FIRST: usize = 10; // u32[m+1] intermediate points of each edge
pub const S_GEOM_LAT: usize = 11; // i32[]
pub const S_GEOM_LON: usize = 12; // i32[]
pub const S_NAME_OFF: usize = 13; // u32[k+1]
pub const S_NAME_BYTES: usize = 14; // utf-8
pub const S_RESTR_FROM: usize = 15; // u32[r] directed edge, sorted
pub const S_RESTR_TO: usize = 16; // u32[r] directed edge | ONLY_BIT
pub const S_GRID_FIRST: usize = 17; // u32[cells+1]
pub const S_GRID_EDGE: usize = 18; // u32[] edges touching each cell
pub const S_CTRL_DEDGE: usize = 19; // u32[c] directed edges whose head node has a traffic control, sorted
pub const S_CTRL_KIND: usize = 20; // u32[c] Control as u32
pub const S_EDGE_LIMIT: usize = 21; // u32[m] posted speed limit km/h: fwd | bwd << 8; 0 = unknown, 255 = none
pub const S_LANE_DEDGE: usize = 22; // u32[l] directed edges with lane data, sorted
pub const S_LANE_PAT: usize = 23; // u32[l] index into the lane patterns | NO_ARROWS
pub const S_LANE_FIRST: usize = 24; // u32[p+1] index into S_LANE_MASK: the lanes of each pattern, left to right
pub const S_LANE_MASK: usize = 25; // u32[] one per lane: `lane` bits
pub const S_POST_CODE: usize = 26; // u32[k] index into names: the postcode, sorted; the towns of one by addresses, most first
pub const S_POST_TOWN: usize = 27; // u32[k] index into names: the town (`addr:city`)
pub const S_POST_LAT: usize = 28; // i32[k] the mean of the town's address nodes with that postcode
pub const S_POST_LON: usize = 29; // i32[k]
pub const S_JUNC_NODE: usize = 30; // u32[j] graph nodes tagged highway=motorway_junction, sorted
pub const S_JUNC_REF: usize = 31; // u32[j] index into names: the exit number (`ref`)
pub const S_JUNC_NAME: usize = 32; // u32[j] index into names: the junction's name
pub const S_SIGN_DEDGE: usize = 33; // u32[s] directed edges of motorway, trunk and ramp ways with signpost tags, sorted
pub const S_SIGN_DEST: usize = 34; // u32[s] index into names: `destination` ("Lindau;Memmingen")
pub const S_SIGN_REF: usize = 35; // u32[s] `destination:ref` ("A 96")
pub const S_SIGN_SYMBOL: usize = 36; // u32[s] `destination:symbol` ("airport;none")
pub const S_SIGN_JREF: usize = 37; // u32[s] `junction:ref`: the exit number on the ramp
pub const S_SIGN_LANES: usize = 38; // u32[s] `destination:lanes` ("München|München|Lindau;Memmingen")
pub const S_SIGN_REF_LANES: usize = 39; // u32[s] `destination:ref:lanes` ("A 96|A 96|A 99")
pub const NSEC: usize = 40;

/// `S_LANE_PAT` bit: only the number of lanes is known (`lanes`), no `turn:lanes` arrows.
pub const NO_ARROWS: u32 = 1 << 31;

/// Lane arrows (`turn:lanes`, OSM wiki Key:turn), one bit each; a lane without arrows (`none` or empty) is 0.
pub mod lane {
    pub const THROUGH: u32 = 1;
    pub const LEFT: u32 = 2;
    pub const SLIGHT_LEFT: u32 = 4;
    pub const SHARP_LEFT: u32 = 8;
    pub const RIGHT: u32 = 16;
    pub const SLIGHT_RIGHT: u32 = 32;
    pub const SHARP_RIGHT: u32 = 64;
    pub const REVERSE: u32 = 128;
    pub const MERGE_TO_LEFT: u32 = 256;
    pub const MERGE_TO_RIGHT: u32 = 512;
    /// not for cars: a bus or bicycle lane (`psv:lanes`, `bus:lanes`, `motor_vehicle:lanes`, ...)
    pub const NO_CAR: u32 = 1 << 15;
    /// The OSM values, in the order an arrow strip draws them in one lane (left to right).
    pub const NAMES: [(u32, &str); 10] = [
        (REVERSE, "reverse"),
        (SHARP_LEFT, "sharp_left"),
        (LEFT, "left"),
        (SLIGHT_LEFT, "slight_left"),
        (THROUGH, "through"),
        (SLIGHT_RIGHT, "slight_right"),
        (RIGHT, "right"),
        (SHARP_RIGHT, "sharp_right"),
        (MERGE_TO_LEFT, "merge_to_left"),
        (MERGE_TO_RIGHT, "merge_to_right"),
    ];
    pub fn name(bit: u32) -> &'static str {
        NAMES.iter().find(|n| n.0 == bit).map_or("none", |n| n.1)
    }
}

/// `S_EDGE_LIMIT` value for "no speed limit" (`maxspeed=none`, German motorways without a sign).
pub const LIMIT_NONE: u8 = 255;

pub const ONLY_BIT: u32 = 1 << 31;

/// Road classes, in order of importance.
pub mod class {
    pub const MOTORWAY: u8 = 0;
    pub const TRUNK: u8 = 1;
    pub const PRIMARY: u8 = 2;
    pub const SECONDARY: u8 = 3;
    pub const TERTIARY: u8 = 4;
    pub const UNCLASSIFIED: u8 = 5;
    pub const RESIDENTIAL: u8 = 6;
    pub const LIVING_STREET: u8 = 7;
    pub const SERVICE: u8 = 8;
}

/// Traffic control met at the end of a directed edge, before entering the junction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    Stop = 1,
    GiveWay = 2,
    Signals = 3,
}

impl Control {
    pub fn from_u32(v: u32) -> Option<Control> {
        match v {
            1 => Some(Control::Stop),
            2 => Some(Control::GiveWay),
            3 => Some(Control::Signals),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeInfo {
    /// km/h, 0 = this direction is not allowed
    pub speed_fwd: u8,
    pub speed_bwd: u8,
    pub class: u8,
    pub roundabout: bool,
    pub link: bool,
    /// not connected to the main network; never snapped to
    pub island: bool,
    /// a property entrance (`service=driveway`) or a farm track (`highway=track`): only used at the very start or
    /// end of a route, never as a shortcut
    pub driveway: bool,
    /// in a tunnel (`tunnel=yes|building_passage|avalanche_protector`): no GPS, the app estimates the position
    pub tunnel: bool,
    /// a farm or field track (`highway=track`, also flagged `driveway`): no side demand when arriving on it
    pub track: bool,
    /// a service road only for those going there (`access=destination|customers`, `service=parking_aisle|
    /// drive-through`: car parks, petrol station forecourts): like a driveway, only the first or last piece of a
    /// route, never a way through nor a loop to turn around (format 6)
    pub destination: bool,
}

impl EdgeInfo {
    pub fn pack(&self) -> u32 {
        self.speed_fwd as u32
            | (self.speed_bwd as u32) << 8
            | (self.class as u32 & 0xF) << 16
            | (self.roundabout as u32) << 20
            | (self.link as u32) << 21
            | (self.island as u32) << 22
            | (self.driveway as u32) << 23
            | (self.tunnel as u32) << 24
            | (self.track as u32) << 25
            | (self.destination as u32) << 26
    }
    pub fn unpack(v: u32) -> EdgeInfo {
        EdgeInfo {
            speed_fwd: v as u8,
            speed_bwd: (v >> 8) as u8,
            class: ((v >> 16) & 0xF) as u8,
            roundabout: v >> 20 & 1 == 1,
            link: v >> 21 & 1 == 1,
            island: v >> 22 & 1 == 1,
            driveway: v >> 23 & 1 == 1,
            tunnel: v >> 24 & 1 == 1,
            track: v >> 25 & 1 == 1,
            destination: v >> 26 & 1 == 1,
        }
    }
    pub fn speed(&self, dir: u32) -> u8 {
        if dir == 0 { self.speed_fwd } else { self.speed_bwd }
    }
}

/// The signpost tags of a way in one driving direction, as in OSM ("" = not tagged): lists are `;`-separated,
/// lanes `|`-separated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sign<'a> {
    pub destination: &'a str,
    pub dest_ref: &'a str,
    pub symbol: &'a str,
    pub junction_ref: &'a str,
    pub lanes: &'a str,
    pub ref_lanes: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub struct GridSpec {
    pub min_lat: i32,
    pub min_lon: i32,
    pub cell: i32,
    pub nx: u32,
    pub ny: u32,
}

// ---------------------------------------------------------------- writing

pub struct Sections {
    pub data: Vec<Vec<u8>>,
}

impl Sections {
    pub fn new() -> Sections {
        Sections { data: vec![Vec::new(); NSEC] }
    }
    pub fn set_u32(&mut self, s: usize, v: &[u32]) {
        self.data[s] = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    }
    pub fn set_i32(&mut self, s: usize, v: &[i32]) {
        self.data[s] = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    }
    pub fn set_bytes(&mut self, s: usize, v: Vec<u8>) {
        self.data[s] = v;
    }

    pub fn write(&self, path: &Path, grid: GridSpec) -> io::Result<()> {
        let table = NSEC * 16;
        let mut off = align8(HEADER + table);
        let mut entries = Vec::with_capacity(NSEC);
        for d in &self.data {
            entries.push((off as u64, d.len() as u64));
            off = align8(off + d.len());
        }
        let mut f = io::BufWriter::new(File::create(path)?);
        let mut head = Vec::with_capacity(HEADER);
        head.extend_from_slice(MAGIC);
        head.extend_from_slice(&VERSION.to_le_bytes());
        head.extend_from_slice(&(NSEC as u32).to_le_bytes());
        head.extend_from_slice(&grid.min_lat.to_le_bytes());
        head.extend_from_slice(&grid.min_lon.to_le_bytes());
        head.extend_from_slice(&grid.cell.to_le_bytes());
        head.extend_from_slice(&grid.nx.to_le_bytes());
        head.extend_from_slice(&grid.ny.to_le_bytes());
        head.resize(HEADER, 0);
        f.write_all(&head)?;
        for (o, l) in &entries {
            f.write_all(&o.to_le_bytes())?;
            f.write_all(&l.to_le_bytes())?;
        }
        let mut pos = HEADER + table;
        for (d, (o, _)) in self.data.iter().zip(&entries) {
            let pad = *o as usize - pos;
            f.write_all(&vec![0u8; pad])?;
            f.write_all(d)?;
            pos = *o as usize + d.len();
        }
        f.flush()
    }
}

fn align8(x: usize) -> usize {
    (x + 7) & !7
}

// ---------------------------------------------------------------- reading

pub struct Graph {
    map: Mmap,
    sec: [(usize, usize); NSEC],
    pub grid: GridSpec,
    /// directed edges entering each node (CSR: first, edges), built on first use
    into: std::sync::OnceLock<(Vec<u32>, Vec<u32>)>,
}

#[derive(Debug)]
pub struct FormatError(pub String);

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for FormatError {}

fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn rd_u64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

impl Graph {
    pub fn open(path: &Path) -> Result<Graph, Box<dyn std::error::Error>> {
        assert!(cfg!(target_endian = "little"), "the .snr format is little-endian");
        let file = File::open(path)?;
        // Safety: the file is treated as read-only; the format is only ever replaced, never edited in place.
        let map = unsafe { Mmap::map(&file)? };
        if map.len() < HEADER + NSEC_6 * 16 || &map[..8] != MAGIC {
            return Err(Box::new(FormatError(format!("{} is not a SideNav routing file", path.display()))));
        }
        let version = rd_u32(&map, 8);
        let want = match version {
            VERSION => NSEC,
            6 => NSEC_6,
            _ => return Err(Box::new(FormatError(format!("format version {version}, this build reads {VERSION} and 6")))),
        };
        let nsec = rd_u32(&map, 12) as usize;
        if nsec != want || map.len() < HEADER + nsec * 16 {
            return Err(Box::new(FormatError(format!("{nsec} sections, expected {want}"))));
        }
        let grid = GridSpec {
            min_lat: rd_u32(&map, 16) as i32,
            min_lon: rd_u32(&map, 20) as i32,
            cell: rd_u32(&map, 24) as i32,
            nx: rd_u32(&map, 28),
            ny: rd_u32(&map, 32),
        };
        // sections a format-6 file lacks stay empty (offset 0 is 8-aligned, length 0)
        let mut sec = [(0usize, 0usize); NSEC];
        for (i, s) in sec.iter_mut().enumerate().take(nsec) {
            let o = rd_u64(&map, HEADER + i * 16) as usize;
            let l = rd_u64(&map, HEADER + i * 16 + 8) as usize;
            if o % 8 != 0 || o + l > map.len() {
                return Err(Box::new(FormatError(format!("section {i} out of bounds"))));
            }
            *s = (o, l);
        }
        Ok(Graph { map, sec, grid, into: std::sync::OnceLock::new() })
    }

    fn u32s(&self, s: usize) -> &[u32] {
        let (o, l) = self.sec[s];
        // Safety: offset is 8-aligned inside a page-aligned mapping, length checked at open.
        unsafe { std::slice::from_raw_parts(self.map.as_ptr().add(o) as *const u32, l / 4) }
    }
    fn i32s(&self, s: usize) -> &[i32] {
        let (o, l) = self.sec[s];
        unsafe { std::slice::from_raw_parts(self.map.as_ptr().add(o) as *const i32, l / 4) }
    }

    pub fn node_count(&self) -> usize {
        self.u32s(S_NODE_LAT).len()
    }
    pub fn edge_count(&self) -> usize {
        self.u32s(S_EDGE_FROM).len()
    }
    pub fn node(&self, n: u32) -> P {
        P::from_e7(self.i32s(S_NODE_LAT)[n as usize], self.i32s(S_NODE_LON)[n as usize])
    }
    /// Allowed directed edges leaving node `n`.
    pub fn out(&self, n: u32) -> &[u32] {
        let f = self.u32s(S_FIRST_OUT);
        &self.u32s(S_OUT)[f[n as usize] as usize..f[n as usize + 1] as usize]
    }
    /// Directed edges entering node `n` (the reverse of `out`, built from it on first use: about 10 MB and a few
    /// tens of milliseconds for Oberbayern).
    pub fn into(&self, n: u32) -> &[u32] {
        let (first, list) = self.into.get_or_init(|| {
            let n = self.node_count();
            let mut first = vec![0u32; n + 1];
            for v in 0..n as u32 {
                for &d in self.out(v) {
                    first[self.d_head(d) as usize + 1] += 1;
                }
            }
            for v in 0..n {
                first[v + 1] += first[v];
            }
            let mut fill = first.clone();
            let mut list = vec![0u32; first[n] as usize];
            for v in 0..n as u32 {
                for &d in self.out(v) {
                    let h = self.d_head(d) as usize;
                    list[fill[h] as usize] = d;
                    fill[h] += 1;
                }
            }
            (first, list)
        });
        &list[first[n as usize] as usize..first[n as usize + 1] as usize]
    }
    pub fn edge_from(&self, e: u32) -> u32 {
        self.u32s(S_EDGE_FROM)[e as usize]
    }
    pub fn edge_to(&self, e: u32) -> u32 {
        self.u32s(S_EDGE_TO)[e as usize]
    }
    pub fn edge_len_m(&self, e: u32) -> f64 {
        self.u32s(S_EDGE_LEN)[e as usize] as f64 / 10.0
    }
    pub fn info(&self, e: u32) -> EdgeInfo {
        EdgeInfo::unpack(self.u32s(S_EDGE_INFO)[e as usize])
    }
    pub fn edge_name(&self, e: u32) -> &str {
        self.name(self.u32s(S_EDGE_NAME)[e as usize])
    }
    pub fn edge_ref(&self, e: u32) -> &str {
        self.name(self.u32s(S_EDGE_REF)[e as usize])
    }
    pub fn name(&self, i: u32) -> &str {
        let off = self.u32s(S_NAME_OFF);
        let (o, l) = self.sec[S_NAME_BYTES];
        let bytes = &self.map[o..o + l];
        std::str::from_utf8(&bytes[off[i as usize] as usize..off[i as usize + 1] as usize]).unwrap_or("")
    }

    /// The towns whose postcode begins with `prefix` (the addresses' `addr:postcode` and `addr:city`): postcode,
    /// town and the middle of its addresses, by postcode, the town with the most addresses first.
    pub fn postcodes(&self, prefix: &str) -> Vec<(&str, &str, P)> {
        let (code, town) = (self.u32s(S_POST_CODE), self.u32s(S_POST_TOWN));
        let (lat, lon) = (self.i32s(S_POST_LAT), self.i32s(S_POST_LON));
        let first = code.partition_point(|&c| self.name(c) < prefix);
        (first..code.len())
            .take_while(|&i| self.name(code[i]).starts_with(prefix))
            .map(|i| (self.name(code[i]), self.name(town[i]), P::from_e7(lat[i], lon[i])))
            .collect()
    }

    /// Full polyline of edge `e` from its `from` node to its `to` node.
    pub fn edge_points(&self, e: u32) -> Vec<P> {
        let f = self.u32s(S_GEOM_FIRST);
        let (a, b) = (f[e as usize] as usize, f[e as usize + 1] as usize);
        let (la, lo) = (self.i32s(S_GEOM_LAT), self.i32s(S_GEOM_LON));
        let mut v = Vec::with_capacity(b - a + 2);
        v.push(self.node(self.edge_from(e)));
        for i in a..b {
            v.push(P::from_e7(la[i], lo[i]));
        }
        v.push(self.node(self.edge_to(e)));
        v
    }

    // ---- directed edges

    pub fn d_tail(&self, d: u32) -> u32 {
        if d & 1 == 0 { self.edge_from(d >> 1) } else { self.edge_to(d >> 1) }
    }
    pub fn d_head(&self, d: u32) -> u32 {
        if d & 1 == 0 { self.edge_to(d >> 1) } else { self.edge_from(d >> 1) }
    }
    pub fn d_speed_kmh(&self, d: u32) -> u8 {
        self.info(d >> 1).speed(d & 1)
    }
    /// Seconds to drive the whole directed edge.
    pub fn d_time(&self, d: u32) -> f64 {
        let s = self.d_speed_kmh(d).max(1) as f64 / 3.6;
        self.edge_len_m(d >> 1) / s
    }
    /// Polyline in driving order.
    pub fn d_points(&self, d: u32) -> Vec<P> {
        let mut v = self.edge_points(d >> 1);
        if d & 1 == 1 {
            v.reverse();
        }
        v
    }
    /// Bearing when entering the directed edge.
    pub fn d_start_bearing(&self, d: u32) -> f64 {
        let p = self.d_points(d);
        crate::geo::bearing(p[0], p[1])
    }
    /// Bearing when leaving the directed edge.
    pub fn d_end_bearing(&self, d: u32) -> f64 {
        let p = self.d_points(d);
        crate::geo::bearing(p[p.len() - 2], p[p.len() - 1])
    }

    /// Whether the turn restrictions allow driving from directed edge `a` into `b`.
    pub fn turn_allowed(&self, a: u32, b: u32) -> bool {
        let from = self.u32s(S_RESTR_FROM);
        let lo = from.partition_point(|&x| x < a);
        let hi = from.partition_point(|&x| x <= a);
        if lo == hi {
            return true;
        }
        let to = &self.u32s(S_RESTR_TO)[lo..hi];
        if to.iter().any(|&t| t & ONLY_BIT != 0) {
            to.iter().any(|&t| t & ONLY_BIT != 0 && t & !ONLY_BIT == b)
        } else {
            !to.contains(&b)
        }
    }

    /// The posted speed limit for driving along directed edge `d` in km/h: None = not mapped,
    /// Some(LIMIT_NONE) = no limit. (The router's travel speed is derived from it; this is what the sign says.)
    pub fn maxspeed(&self, d: u32) -> Option<u8> {
        let v = self.u32s(S_EDGE_LIMIT)[(d >> 1) as usize] >> (8 * (d & 1)) & 0xFF;
        if v == 0 { None } else { Some(v as u8) }
    }

    /// The traffic control (stop sign, give way, traffic lights) at the end of directed edge `d`, from OSM.
    pub fn control(&self, d: u32) -> Option<Control> {
        let ds = self.u32s(S_CTRL_DEDGE);
        let i = ds.binary_search(&d).ok()?;
        Control::from_u32(self.u32s(S_CTRL_KIND)[i])
    }

    /// The lanes at the end of directed edge `d`, left to right in the driving direction, as `lane` bits; the bool
    /// says whether they carry arrows (`turn:lanes`) or only their number is known (`lanes`). None: not mapped, or
    /// a single lane without arrows.
    pub fn lanes(&self, d: u32) -> Option<(&[u32], bool)> {
        let ds = self.u32s(S_LANE_DEDGE);
        let i = ds.binary_search(&d).ok()?;
        let p = self.u32s(S_LANE_PAT)[i];
        let k = (p & !NO_ARROWS) as usize;
        let f = self.u32s(S_LANE_FIRST);
        Some((&self.u32s(S_LANE_MASK)[f[k] as usize..f[k + 1] as usize], p & NO_ARROWS == 0))
    }

    /// The exit number and name of a motorway junction node (`highway=motorway_junction`, `ref`, `name`); "" when
    /// not tagged.
    pub fn junction(&self, n: u32) -> Option<(&str, &str)> {
        let i = self.u32s(S_JUNC_NODE).binary_search(&n).ok()?;
        Some((self.name(self.u32s(S_JUNC_REF)[i]), self.name(self.u32s(S_JUNC_NAME)[i])))
    }

    /// The signpost tags of the way directed edge `d` belongs to, in its driving direction (motorways, trunk roads
    /// and ramps only).
    pub fn sign(&self, d: u32) -> Option<Sign<'_>> {
        let i = self.u32s(S_SIGN_DEDGE).binary_search(&d).ok()?;
        let f = |s: usize| self.name(self.u32s(s)[i]);
        Some(Sign {
            destination: f(S_SIGN_DEST),
            dest_ref: f(S_SIGN_REF),
            symbol: f(S_SIGN_SYMBOL),
            junction_ref: f(S_SIGN_JREF),
            lanes: f(S_SIGN_LANES),
            ref_lanes: f(S_SIGN_REF_LANES),
        })
    }

    pub fn control_count(&self) -> usize {
        self.u32s(S_CTRL_DEDGE).len()
    }

    pub fn restriction_count(&self) -> usize {
        self.u32s(S_RESTR_FROM).len()
    }

    /// Edges that have a segment in grid cell (cx, cy).
    pub fn cell_edges(&self, cx: u32, cy: u32) -> &[u32] {
        if cx >= self.grid.nx || cy >= self.grid.ny {
            return &[];
        }
        let c = (cy * self.grid.nx + cx) as usize;
        let f = self.u32s(S_GRID_FIRST);
        &self.u32s(S_GRID_EDGE)[f[c] as usize..f[c + 1] as usize]
    }
}
