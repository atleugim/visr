//! First-run setup: when herdr-core is missing or out of date, offer to install it with its own
//! official installer. The installer and the list of releases also serve updates from Settings.

pub(crate) mod install;
pub(crate) mod manifest;
mod view;

pub(crate) use view::{Launch, Setup, override_warning, reason, refusal_message};
