//! The inputs that an exercise's generators write, each run twice to tell a random one (ADR-0048, D23)

use std::{io, iter, time::Duration};

use content::{
    Diagnostic,
    assessment::{MAX_CASE_FILE, Recipe},
};
use publisher::Generator;

use super::{GeneratedCase, Proving, not_built};
use crate::{
    BuildFailure, Outcome, Pack,
    judging::{Run, outputs},
    suite::Nonce,
};

const TIME: Duration = Duration::from_secs(10);

/// The input of each generated case whose generator wrote one
pub(super) async fn generate<'a>(
    proving: &'a Proving<'_>,
    found: &mut Vec<Diagnostic>,
) -> io::Result<Vec<(&'a GeneratedCase, Vec<u8>)>> {
    let mut written = Vec::new();
    for (name, generator, pack) in &proving.generators {
        let name = name.as_str();
        let cases = proving.generated.iter();
        let cases: Vec<_> = cases
            .filter(|case| case.recipe.by.as_str() == name)
            .collect();
        let recipes: Vec<_> = cases.iter().map(|case| &case.recipe).collect();
        match inputs(generator, pack, &recipes).await? {
            Ok(inputs) => {
                for (case, input) in cases.into_iter().zip(inputs) {
                    match input {
                        Ok(input) => written.push((case, input)),
                        Err(why) => {
                            let why = format!("generators/{name}: {why}");
                            found.push(proving.refused(case.visibility, &case.name, &why))
                        }
                    }
                }
            }
            Err(failure) => {
                let dir = proving.exercise.dir().join("generators").join(name);
                found.push(not_built(&dir.join(generator.pack.as_str()), &failure));
            }
        }
    }
    Ok(written)
}

/// Each recipe's input, or why it has none
type Inputs = Vec<Result<Vec<u8>, &'static str>>;

async fn inputs(
    generator: &Generator,
    pack: &Pack,
    recipes: &[&Recipe],
) -> io::Result<Result<Inputs, BuildFailure>> {
    let args: Vec<Vec<String>> = recipes.iter().map(|recipe| arguments(recipe)).collect();
    let runs: Vec<Run> = args
        .iter()
        .flat_map(|args| iter::repeat_n(Run { args, input: b"" }, 2))
        .collect();
    let name = format!("generate-{}", Nonce::new()?.as_str());
    let outcomes = match outputs(&name, pack, &generator.files, &runs, TIME).await? {
        Ok(outcomes) => outcomes,
        Err(failure) => return Ok(Err(failure)),
    };
    let mut outcomes = outcomes.into_iter();
    let pairs = iter::from_fn(|| Some([outcomes.next()?, outcomes.next()?]));
    Ok(Ok(pairs.map(input).collect()))
}

fn arguments(recipe: &Recipe) -> Vec<String> {
    iter::once(recipe.seed.to_string())
        .chain(recipe.args.as_slice().iter().cloned())
        .collect()
}

fn input([first, second]: [Outcome; 2]) -> Result<Vec<u8>, &'static str> {
    let late = "timed out after 10 seconds";
    let (first, second) = (written(&first, late)?, written(&second, late)?);
    if first != second {
        return Err("wrote two different inputs for one seed");
    }
    Ok(first.to_vec())
}

/// The whole output of a program that succeeded, else `late` or another reason
pub(super) fn written<'a>(
    outcome: &'a Outcome,
    late: &'static str,
) -> Result<&'a [u8], &'static str> {
    match outcome {
        Outcome::TimedOut => Err(late),
        Outcome::Exited { status, .. } if !status.success() => Err("crashed"),
        Outcome::Exited { stdout, .. } if stdout.len() as u64 > MAX_CASE_FILE => {
            Err("wrote more than 16 MiB")
        }
        Outcome::Exited { stdout, .. } => Ok(stdout),
    }
}

#[cfg(test)]
mod tests {
    use contracts::{File, Files};

    use super::*;
    use crate::prove::{
        expected::tests::exited,
        tests::{content, packs},
    };

    fn recipe(args: &[&str], seed: u64) -> Recipe {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        Recipe {
            by: "big".parse().unwrap(),
            args: args.try_into().unwrap(),
            seed,
        }
    }

    fn generator(pack: &str, path: &str, source: &str) -> Generator {
        let file = File {
            path: path.parse().unwrap(),
            source: source.to_string(),
        };
        Generator {
            pack: pack.parse().unwrap(),
            files: Files::try_from(vec![file]).unwrap(),
        }
    }

    async fn generated(generator: &Generator, recipes: &[Recipe]) -> Result<Inputs, BuildFailure> {
        let recipes: Vec<&Recipe> = recipes.iter().collect();
        inputs(generator, &packs()[&generator.pack], &recipes)
            .await
            .unwrap()
    }

    async fn python(source: &str) -> Result<Vec<u8>, &'static str> {
        let generator = generator("python", "main.py", source);
        generated(&generator, &[recipe(&[], 7)])
            .await
            .unwrap()
            .remove(0)
    }

    #[test]
    fn seed_comes_before_args() {
        assert_eq!(arguments(&recipe(&["100", "a b"], 7)), ["7", "100", "a b"]);
    }

    #[test]
    fn same_outputs_are_an_input() {
        assert_eq!(input([exited(0, "1"), exited(0, "1")]), Ok(b"1".to_vec()));
    }

    #[test]
    fn different_outputs_are_refused() {
        let message = "wrote two different inputs for one seed";
        assert_eq!(input([exited(0, "1"), exited(0, "2")]), Err(message));
    }

    #[test]
    fn either_failed_run_is_refused() {
        assert_eq!(input([exited(1, "1"), exited(0, "1")]), Err("crashed"));
        let message = "timed out after 10 seconds";
        assert_eq!(input([exited(0, "1"), Outcome::TimedOut]), Err(message));
    }

    #[test]
    fn largest_input_is_a_case_file() {
        let largest = "1".repeat(MAX_CASE_FILE as usize);
        assert!(written(&exited(0, &largest), "late").is_ok());
        let longer = exited(0, &(largest + "1"));
        assert_eq!(written(&longer, "late"), Err("wrote more than 16 MiB"));
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn each_recipe_has_its_input() {
        let list = "[[case]]\nname = \"big\"\n\
                    [[case]]\nname = \"large\"\ngenerate = { by = \"big\", seed = 7 }\n";
        let source = "import sys; print(*sys.argv[1:], sep='|')\n";
        let content = content(
            "generate",
            &[
                ("assessment/hidden/cases.toml", list),
                ("generators/big/python/main.py", source),
                ("solution/python/main.py", "print(3)\n"),
            ],
        );
        let validated = publisher::validate(&content).unwrap();
        let sum = &validated.exercises()[&"sum".parse().unwrap()];
        let generator = &sum.generators()[&"big".parse().unwrap()];
        let recipes = [recipe(&["100", "a b"], 7), recipe(&[], 8)];
        let expected = [Ok(b"7|100|a b\n".to_vec()), Ok(b"8\n".to_vec())];
        assert_eq!(generated(generator, &recipes).await.unwrap(), expected);
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn random_generator_is_refused() {
        let message = "wrote two different inputs for one seed";
        let source = "import random; print(random.random())\n";
        assert_eq!(python(source).await, Err(message));
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn cut_input_is_refused() {
        let source = format!("print('1' * {MAX_CASE_FILE})\n");
        assert_eq!(python(&source).await, Err("wrote more than 16 MiB"));
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn compiled_generator_runs() {
        let source = "#include <stdio.h>\nint main(int n, char **args) { puts(args[n - 1]); }\n";
        let generator = generator("c", "main.c", source);
        let inputs = generated(&generator, &[recipe(&["5"], 7)]).await.unwrap();
        assert_eq!(inputs, [Ok(b"5\n".to_vec())]);
    }

    #[ignore = "needs Docker with runsc"]
    #[tokio::test]
    async fn unbuilt_generator_is_told() {
        let generator = generator("c", "main.c", "int main(\n");
        let result = generated(&generator, &[recipe(&[], 7)]).await;
        assert!(matches!(result, Err(BuildFailure::Failed { .. })));
    }
}
