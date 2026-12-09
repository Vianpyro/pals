//! A person on the platform, whichever provider signs them in (ADR-0049)

use uuid::Uuid;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AccountId(Uuid);

impl AccountId {
    pub fn uuid(self) -> Uuid {
        self.0
    }
}

impl From<Uuid> for AccountId {
    fn from(id: Uuid) -> Self {
        Self(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_keeps_its_uuid() {
        let id = Uuid::from_u128(7);
        assert_eq!(AccountId::from(id).uuid(), id);
    }
}
