use super::{ExternalInfo, Source};
use crate::{Kind, Preview};

/// Files stored on a disk: uploads, and files that code adds. Always registered.
///
/// Use it in folder rules to accept only files: `sources = [Disk]`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Disk;

impl Source for Disk {
    const NAME: &'static str = "disk";

    fn kind(&self, _id: &str) -> Kind {
        Kind::Other
    }

    fn is_valid_id(&self, _id: &str) -> bool {
        false
    }

    fn preview(&self, _id: &str, _info: &ExternalInfo) -> Preview {
        Preview::None
    }
}

/// Models of the app placed in folders as records. Always registered.
///
/// Use it in folder rules to accept records: `sources = [Record]`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Record;

impl Source for Record {
    const NAME: &'static str = "record";

    fn kind(&self, _id: &str) -> Kind {
        Kind::Record
    }

    fn is_valid_id(&self, _id: &str) -> bool {
        false
    }

    fn preview(&self, _id: &str, _info: &ExternalInfo) -> Preview {
        Preview::None
    }
}
