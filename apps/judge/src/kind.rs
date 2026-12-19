//! What a job runs (ADR-0040)

use content::Visibility;

#[derive(sqlx::Type, Debug, Clone, Copy, PartialEq, Eq)]
#[sqlx(type_name = "job_kind", rename_all = "kebab-case")]
pub enum JobKind {
    Precheck,
    Check,
    Final,
}

impl JobKind {
    pub fn runs(self, visibility: Visibility) -> bool {
        match self {
            Self::Precheck => visibility == Visibility::Visible,
            Self::Check | Self::Final => true,
        }
    }

    /// A check stops running hidden cases after a failure, so the student learns only that one fails (ADR-0040)
    pub fn runs_after_failure(self, visibility: Visibility) -> bool {
        self != Self::Check || visibility == Visibility::Visible
    }

    /// A hidden case is never reported, and nobody waits for a final job (ADR-0030)
    pub fn reports(self, visibility: Visibility) -> bool {
        self != Self::Final && visibility == Visibility::Visible
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Visibility::{Hidden, Visible};

    #[test]
    fn precheck_runs_only_visible_cases() {
        assert!(JobKind::Precheck.runs(Visible));
        assert!(!JobKind::Precheck.runs(Hidden));
    }

    #[test]
    fn test_run_reports_only_visible() {
        for kind in [JobKind::Precheck, JobKind::Check] {
            assert!(kind.reports(Visible));
            assert!(!kind.reports(Hidden));
        }
    }

    #[test]
    fn a_final_job_reports_nothing() {
        assert!(!JobKind::Final.reports(Visible));
        assert!(!JobKind::Final.reports(Hidden));
    }

    #[test]
    fn check_and_final_run_every_case() {
        for kind in [JobKind::Check, JobKind::Final] {
            assert!(kind.runs(Visible));
            assert!(kind.runs(Hidden));
        }
    }

    #[test]
    fn check_skips_hidden_after_failure() {
        assert!(JobKind::Check.runs_after_failure(Visible));
        assert!(!JobKind::Check.runs_after_failure(Hidden));
    }

    #[test]
    fn other_kinds_run_on_after_failure() {
        assert!(JobKind::Precheck.runs_after_failure(Visible));
        for visibility in [Visible, Hidden] {
            assert!(JobKind::Final.runs_after_failure(visibility));
        }
    }
}
