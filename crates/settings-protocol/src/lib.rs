#[cfg(feature = "client")]
pub mod client;
mod description;
mod fields;
mod registration;
#[cfg(feature = "service")]
pub mod service;

pub use description::{
    Button, Card, Changes, Choice, Description, Field, Group, Health, Input, Item, Kind, Live,
    Monitor, PROTOCOL, Page, Sets, Step, Tab, Typed, View, When, is_a_colour,
};
pub use registration::{FOLDER, Registration, find, folders};

pub const INTERFACE: &str = "org.zest.Settings1";
pub const PATH: &str = "/org/zest/Settings1";
