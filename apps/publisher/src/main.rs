//! Validates course content and publishes immutable releases.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::ExitCode,
};

use content::assessment::Generated;
use publisher::{Failure, Proof};

const USAGE: &str =
    "usage: publisher validate <content> | publisher publish <content> <course> <proof> <visible>";

enum Command {
    Validate {
        content: PathBuf,
    },
    Publish {
        content: PathBuf,
        course: PathBuf,
        proof: PathBuf,
        /// The generated data of the visible cases
        visible: PathBuf,
    },
}

impl Command {
    fn parse(mut args: impl Iterator<Item = OsString>) -> Option<Self> {
        let command = match args.next()?.to_str()? {
            "validate" => Self::Validate {
                content: args.next()?.into(),
            },
            "publish" => Self::Publish {
                content: args.next()?.into(),
                course: args.next()?.into(),
                proof: args.next()?.into(),
                visible: args.next()?.into(),
            },
            _ => return None,
        };
        args.next().is_none().then_some(command)
    }
}

fn main() -> ExitCode {
    let Some(command) = Command::parse(env::args_os().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let result = match command {
        Command::Validate { content } => publisher::validate(&content).map(drop),
        Command::Publish {
            content,
            course,
            proof,
            visible,
        } => publish(&content, &course, &proof, &visible)
            .map(|release| println!("{}", release.display())),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Invalid(found)) => {
            eprintln!("{found}");
            ExitCode::FAILURE
        }
        Err(Failure::Io(error)) => {
            eprintln!("publisher: {error}");
            ExitCode::FAILURE
        }
    }
}

fn publish(
    content: &Path,
    course: &Path,
    proof: &Path,
    visible: &Path,
) -> Result<PathBuf, Failure> {
    let validated = publisher::validate(content)?;
    let admitted = Proof::read(proof)?.admit(validated, &Generated::at(visible))?;
    Ok(publisher::publish(course, &admitted)?)
}
