//! pandablack: a black-like Markdown formatter on pandadown, with
//! panblack's configuration (`.panblack.yaml`) and guarantee, for the
//! formats pandadown reads (`commonmark`, `commonmark_x`, `gfm`, `pfm`).
//!
//! The library has no input or output of its own, no threads and no clock:
//! the caller reads the files, gives the texts, and writes what it is
//! given back. The same profile gives the same bytes in a command line
//! tool and in an editor.
//!
//! ```
//! use pandablack::{Config, Outcome};
//!
//! let yaml = "- paths: [docs]\n  check: [source, html]\n  pandoc:\n    from: gfm\n    wrap: preserve\n";
//! let config = Config::parse(yaml, ".panblack.yaml", &mut |_| Err("no defaults files".into())).unwrap();
//! let profile = config.profile_for("docs/a.md").unwrap().expect("a profile covers it");
//!
//! match pandablack::format("Some *text*\n===\n", profile) {
//!     Outcome::Formatted { text, edits, .. } => {
//!         assert_eq!(text, "# Some *text*\n");
//!         // for an editor: the changes, word by word, to the original
//!         assert_eq!(pandablack::apply("Some *text*\n===\n", &edits), text);
//!     }
//!     other => panic!("{other:?}"),
//! }
//! ```
//!
//! - [`Config::parse`]: the profiles, or why the configuration cannot be
//!   honoured ([`ConfigError`]: pandoc's markdown, notebooks, a check or an
//!   option pandadown does not have, all refused with a message that sends
//!   the person to panblack).
//! - [`Config::profile_for`]: the profile that covers a file.
//! - [`format`]: [`Outcome::Unchanged`], [`Outcome::Formatted`] (the text
//!   and its [`Edit`]s) or [`Outcome::Rejected`] (the failed checks and
//!   the first line that would read differently).
//! - [`unified_diff`]: for `--diff`.

#![forbid(unsafe_code)]

mod config;
mod diff;
mod format;
mod glob;
mod normalize;
mod yaml;

pub use config::{
    Check, Config, ConfigError, Eol, ErrorKind, Overlap, Profile, Raw, STARTER_CONFIG,
};
pub use diff::{Edit, apply, edits, unified_diff};
pub use format::{CheckFailure, Outcome, Rejection, format};
pub use glob::Exclude;
pub use normalize::{Normalization, normalize};
pub use pandadown;
