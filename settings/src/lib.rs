//! pcbash's settings program: the window, the tray icon and the notifications. Everything it knows comes from the service's pipe
//! (docs/DESIGN.md). It shows what the log says and nothing more: an app "asked for" a place, never "read" it.

pub mod apply;
pub mod ask;
pub mod demo;
pub mod facts;
pub mod link;
pub mod log;
pub mod places;
pub mod raster;
pub mod report;
pub mod rtl;
pub mod rules;
pub mod text;
pub mod theme;
pub mod timeline;
pub mod tray;
pub mod ui;
pub mod win;
