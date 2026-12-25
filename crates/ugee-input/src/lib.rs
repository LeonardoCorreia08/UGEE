mod error;
mod model;

pub use error::InputProfileError;
pub use model::{
    AxisDirection, ControlBinding, DeviceMatch, HatDirection, InputProfile,
    InputProfileCatalog, InputSource, LogicalControl,
};
