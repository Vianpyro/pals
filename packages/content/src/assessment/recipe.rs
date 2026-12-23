//! The recipe of a case that a generator writes at publication (ADR-0048)

use contracts::Id;
use serde::Deserialize;

/// The run of `generators/<by>/` that writes the case's input
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub by: Id,
    pub args: Args,
    pub seed: u64,
}

/// Arguments that a command line can carry
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Vec<String>")]
pub struct Args(Vec<String>);

impl Args {
    const MAX_BYTES: usize = 4096;

    pub fn as_slice(&self) -> &[String] {
        &self.0
    }
}

impl TryFrom<Vec<String>> for Args {
    type Error = &'static str;

    fn try_from(args: Vec<String>) -> Result<Self, Self::Error> {
        // Each argument ends with a NUL, so any empty one takes a byte too
        let bytes: usize = args.iter().map(|arg| arg.len() + 1).sum();
        (bytes <= Self::MAX_BYTES).ok_or("expected at most 4096 bytes of arguments")?;
        (!args.iter().any(|arg| arg.contains('\0'))).ok_or("an argument holds a NUL character")?;
        Ok(Self(args))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(args: &[&str]) -> Result<Args, &'static str> {
        Args::try_from(args.iter().map(ToString::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn args_keep_their_order() {
        assert_eq!(args(&["b", "", "a"]).unwrap().as_slice(), ["b", "", "a"]);
    }

    #[test]
    fn nul_argument_refused() {
        assert_eq!(args(&["a\0b"]), Err("an argument holds a NUL character"));
    }

    #[test]
    fn oversized_args_refused() {
        let longest = "x".repeat(4095);
        assert!(args(&[&longest]).is_ok());
        let too_long = Err("expected at most 4096 bytes of arguments");
        assert_eq!(args(&[&longest, ""]), too_long);
    }
}
