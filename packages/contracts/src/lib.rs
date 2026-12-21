//! Versioned JSON Schemas shared by the components, and their Rust types.
//!
//! The types the API exchanges with the web interface also have a TypeScript twin in `bindings/`,
//! written by `cargo test -p contracts` (ts-rs). CI fails when the committed ones differ.

mod access;
mod account;
mod build;
mod capability;
mod case;
mod catalog;
mod draft;
mod email;
mod file;
mod grade;
mod id;
mod preferences;
mod provider;
mod run;
mod session;
mod space;
mod subject;
mod submission;
mod work;

pub use access::Access;
pub use account::AccountId;
pub use build::{BuildOutcome, BuildResult};
pub use capability::Capability;
pub use case::{CaseOutcome, CaseResult, CaseVerdict, TestOutcome, VisibleCase};
pub use catalog::{CatalogEntry, ExerciseEntry};
pub use draft::{Draft, DraftSaved, DraftWrite};
pub use email::{Email, InvalidEmail};
pub use file::{File, FilePath, Files, InvalidFiles, InvalidPath, MAX_FILES, MAX_SOURCE};
pub use grade::{Grade, Invitation, InvitationStatus, ResultRow, StudentGrade};
pub use id::{Id, InvalidId};
pub use preferences::{Preferences, ThemePreference};
pub use provider::{InvalidProviderLabel, InvalidProviderSlug, ProviderLabel, ProviderSlug};
pub use run::{Run, RunStatus};
pub use session::{Credentials, Identity, SignInFailure, SignInOptions, SignInProvider};
pub use space::SpaceEntry;
pub use subject::{InvalidSubject, LdapSubject, OidcSubject, Subject};
pub use submission::{RunKind, Submission, Submitted};
pub use work::Work;
