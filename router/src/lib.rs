//! SideNav router: an offline car router whose search honours the side of the street the destination is on.
//!
//! - [`build`] turns an OSM extract into one `.snr` file,
//! - [`format::Graph`] opens that file through mmap,
//! - [`corrections`] holds the user's own fixes to the map (a missing stop sign, ...),
//! - [`route::route`] finds a path, [`guide::describe`] turns it into instructions, [`lanes`] adds lane advice.

pub mod build;
pub mod corrections;
pub mod format;
pub mod geo;
pub mod guide;
pub mod lanes;
pub mod route;
pub mod speech;

pub use format::Graph;
pub use geo::P;
pub use guide::{Lang, Route};
pub use route::{Optimize, Options, Side};

/// One call from coordinates to a described route; the entry point for the CLI, the tests and the Android layer.
pub fn plan(g: &Graph, from: P, to: P, opts: &Options, lang: Lang) -> Result<Route, route::RouteError> {
    let path = route::route(g, from, to, opts)?;
    Ok(guide::describe(g, &path, opts.side, lang))
}
